//! Cifrado de la conexión por Wi-Fi.
//!
//! El PC crea UNA vez su propia "autoridad" (un certificado raíz, CA) y la guarda en la carpeta de configuración. Esa CA
//! se instala en el móvil una sola vez. Con ella, el PC firma en cada arranque un certificado para sus direcciones IP de
//! casa, y Chrome lo acepta como cualquier web segura (candado, sin avisos).
//!
//! La CA está LIMITADA (name constraints): solo vale para direcciones privadas (192.168.x.x, 10.x.x.x, 172.16-31.x.x).
//! Aunque alguien robara su clave, no podría usarla para hacerse pasar por ninguna web de internet.

use crate::config;
use rcgen::{
    BasicConstraints, CertificateParams, CidrSubnet, DistinguishedName, DnType, ExtendedKeyUsagePurpose, GeneralSubtree,
    IsCa, Issuer, KeyPair, KeyUsagePurpose, NameConstraints, SanType,
};
use sha2::{Digest, Sha256};
use std::net::Ipv4Addr;
use std::sync::{Arc, RwLock};
#[allow(deprecated)] // el proveedor «ring» no trae cifrado post-cuántico; para una red de casa no hace falta
use tokio_rustls::rustls::crypto::ring::{default_provider, sign::any_supported_type};
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio_rustls::rustls::server::{ClientHello, ResolvesServerCert};
use tokio_rustls::rustls::sign::CertifiedKey;
use tokio_rustls::rustls::ServerConfig;

pub struct Autoridad {
    clave: KeyPair,
    params: CertificateParams,
    /// El certificado de la CA tal como se instala en el móvil (DER).
    pub der: Vec<u8>,
}

impl Autoridad {
    /// Carga la CA de la carpeta de configuración o la crea la primera vez.
    pub fn cargar() -> Result<Self, String> {
        let dir = config::carpeta();
        let (ruta_clave, ruta_cert, ruta_id) = (dir.join("ca-clave.pem"), dir.join("ca.der"), dir.join("ca-id.txt"));
        if let (Ok(pem), Ok(der), Ok(id)) =
            (std::fs::read_to_string(&ruta_clave), std::fs::read(&ruta_cert), std::fs::read_to_string(&ruta_id))
        {
            if let Ok(clave) = KeyPair::from_pem(&pem) {
                return Ok(Self { clave, params: params_ca(id.trim()), der });
            }
        }
        // primera vez (o archivos dañados): una CA nueva. Los móviles tendrán que instalarla otra vez.
        let id = config::aleatorio(4);
        let clave = KeyPair::generate().map_err(|e| e.to_string())?;
        let params = params_ca(&id);
        let cert = params.self_signed(&clave).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        escribir_privado(&ruta_clave, clave.serialize_pem().as_bytes())?;
        std::fs::write(&ruta_cert, cert.der()).map_err(|e| e.to_string())?;
        std::fs::write(&ruta_id, &id).map_err(|e| e.to_string())?;
        Ok(Self { clave, params, der: cert.der().to_vec() })
    }

    /// Huella corta para comprobar a ojo que el certificado del móvil es el de tu PC: "AB12 CD34".
    pub fn huella_corta(&self) -> String {
        let h = config::hex(&Sha256::digest(&self.der)).to_uppercase();
        format!("{} {}", &h[0..4], &h[4..8])
    }

    /// Certificado del servidor para estas IPs, firmado por la CA (válido 397 días; se crea de nuevo en cada arranque).
    fn certificado_para(&self, ips: &[Ipv4Addr]) -> Result<Arc<CertifiedKey>, String> {
        let mut p = CertificateParams::default();
        let mut dn = DistinguishedName::new();
        dn.push(DnType::CommonName, "Phone Deck");
        p.distinguished_name = dn;
        p.subject_alt_names = ips.iter().map(|ip| SanType::IpAddress((*ip).into())).collect();
        p.is_ca = IsCa::ExplicitNoCa;
        p.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        p.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        let ahora = time::OffsetDateTime::now_utc();
        p.not_before = ahora - time::Duration::days(1);
        p.not_after = ahora + time::Duration::days(397);
        let clave = KeyPair::generate().map_err(|e| e.to_string())?;
        let emisor = Issuer::from_params(&self.params, &self.clave);
        let cert = p.signed_by(&clave, &emisor).map_err(|e| e.to_string())?;
        let firma = any_supported_type(&PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(clave.serialize_der())))
            .map_err(|e| e.to_string())?;
        Ok(Arc::new(CertifiedKey::new(vec![cert.der().clone(), CertificateDer::from(self.der.clone())], firma)))
    }
}

fn params_ca(id: &str) -> CertificateParams {
    let mut p = CertificateParams::default();
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, format!("Phone Deck - certificado de tu PC ({id})"));
    dn.push(DnType::OrganizationName, "Phone Deck");
    p.distinguished_name = dn;
    p.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    p.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    p.name_constraints = Some(NameConstraints {
        permitted_subtrees: vec![
            GeneralSubtree::IpAddress(CidrSubnet::from_v4_prefix([192, 168, 0, 0], 16)),
            GeneralSubtree::IpAddress(CidrSubnet::from_v4_prefix([10, 0, 0, 0], 8)),
            GeneralSubtree::IpAddress(CidrSubnet::from_v4_prefix([172, 16, 0, 0], 12)),
        ],
        excluded_subtrees: vec![],
    });
    // fechas fijas: así los datos de la CA son siempre los mismos al reconstruirla para firmar
    p.not_before = rcgen::date_time_ymd(2025, 1, 1);
    p.not_after = rcgen::date_time_ymd(2045, 1, 1);
    p
}

fn escribir_privado(ruta: &std::path::Path, datos: &[u8]) -> Result<(), String> {
    std::fs::write(ruta, datos).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(ruta, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// Entrega a cada conexión el certificado actual; se puede cambiar en marcha si cambia la IP del PC.
#[derive(Debug)]
pub struct Selector {
    actual: RwLock<Option<Arc<CertifiedKey>>>,
}

impl ResolvesServerCert for Selector {
    fn resolve(&self, _: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        self.actual.read().unwrap().clone()
    }
}

pub struct Cifrado {
    pub ca: Autoridad,
    selector: Arc<Selector>,
    ips: RwLock<Vec<Ipv4Addr>>,
}

impl Cifrado {
    pub fn nuevo(ca: Autoridad) -> Arc<Self> {
        Arc::new(Self { ca, selector: Arc::new(Selector { actual: RwLock::new(None) }), ips: RwLock::new(Vec::new()) })
    }

    /// Pone al día el certificado si las IPs del PC han cambiado. Devuelve true si cambió algo.
    pub fn actualizar(&self, ips: &[Ipv4Addr]) -> bool {
        if *self.ips.read().unwrap() == ips || ips.is_empty() {
            return false;
        }
        match self.ca.certificado_para(ips) {
            Ok(c) => {
                *self.selector.actual.write().unwrap() = Some(c);
                *self.ips.write().unwrap() = ips.to_vec();
                true
            }
            Err(e) => {
                eprintln!("No se pudo crear el certificado: {e}");
                false
            }
        }
    }

    #[allow(deprecated)]
    pub fn config(&self) -> Arc<ServerConfig> {
        let mut c = ServerConfig::builder_with_provider(Arc::new(default_provider()))
            .with_safe_default_protocol_versions()
            .expect("TLS")
            .with_no_client_auth()
            .with_cert_resolver(self.selector.clone());
        c.alpn_protocols = vec![b"http/1.1".to_vec()];
        Arc::new(c)
    }
}
