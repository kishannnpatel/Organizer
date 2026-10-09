//! Accès au SMC d'Apple par IOKit : le seul code `unsafe` du dépôt.
//!
//! Protocole : structure de 80 octets échangée avec le service `AppleSMC` par
//! `IOConnectCallStructMethod`, sélecteur 2 (documenté par hholtmann/smcFanControl et
//! MacFanControl, MIT). Lire ne demande pas de droits ; écrire exige root (firmware).
#![allow(unsafe_code)]

use std::ffi::{CString, c_char, c_void};

use crate::fans::{Smc, SmcError};

type KernReturn = i32;
type MachPort = u32;

const KERNEL_INDEX_SMC: u32 = 2;
const CMD_READ_BYTES: u8 = 5;
const CMD_WRITE_BYTES: u8 = 6;
const CMD_READ_KEYINFO: u8 = 9;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Version {
    major: u8,
    minor: u8,
    build: u8,
    reserved: u8,
    release: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PLimit {
    version: u16,
    length: u16,
    cpu: u32,
    gpu: u32,
    mem: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct KeyInfo {
    data_size: u32,
    data_type: u32,
    attributes: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct KeyData {
    key: u32,
    vers: Version,
    p_limit: PLimit,
    key_info: KeyInfo,
    result: u8,
    status: u8,
    data8: u8,
    data32: u32,
    bytes: [u8; 32],
}

// La taille est fixée par le firmware : une erreur de disposition serait une écriture
// à côté de la bonne clé. Vérifiée à la compilation.
const _: () = assert!(std::mem::size_of::<KeyData>() == 80);

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    fn IOServiceGetMatchingService(main_port: MachPort, matching: *mut c_void) -> MachPort;
    fn IOServiceOpen(
        service: MachPort,
        owning_task: MachPort,
        kind: u32,
        connect: *mut MachPort,
    ) -> KernReturn;
    fn IOServiceClose(connect: MachPort) -> KernReturn;
    fn IOObjectRelease(object: MachPort) -> KernReturn;
    fn IOConnectCallStructMethod(
        connection: MachPort,
        selector: u32,
        input: *const c_void,
        input_size: usize,
        output: *mut c_void,
        output_size: *mut usize,
    ) -> KernReturn;
}

unsafe extern "C" {
    static mach_task_self_: MachPort;
    fn geteuid() -> u32;
    fn signal(signum: i32, handler: usize) -> usize;
}

/// Vrai si le processus tourne en root (écriture SMC possible).
pub fn is_root() -> bool {
    // SAFETY: geteuid n'a ni argument ni effet de bord et ne peut pas échouer.
    unsafe { geteuid() == 0 }
}

/// Ignore SIGHUP, SIGINT et SIGTERM : le helper ne meurt pas en laissant un ventilateur en
/// manuel. Il s'arrête de lui-même (silence de l'app, `quit`), en rendant la main au
/// constructeur. Seul SIGKILL (root) le coupe net ; le SMC reprend alors au redémarrage.
pub fn ignore_termination_signals() {
    const SIG_IGN: usize = 1;
    for signum in [1, 2, 15] {
        // SAFETY: SIG_IGN n'installe aucun code à nous ; signal() n'a pas d'autre effet.
        unsafe {
            signal(signum, SIG_IGN);
        }
    }
}

/// Connexion ouverte au service AppleSMC, fermée au `Drop`.
pub struct AppleSmc {
    connection: MachPort,
}

impl AppleSmc {
    /// Ouvre le service AppleSMC.
    pub fn open() -> Result<Self, SmcError> {
        let name = CString::new("AppleSMC").map_err(|_| SmcError::Unavailable("nom".into()))?;
        // SAFETY: `name` est une chaîne C valide pendant l'appel ; IOServiceMatching renvoie
        // un dictionnaire (ou NULL) que IOServiceGetMatchingService consomme.
        let service = unsafe {
            let matching = IOServiceMatching(name.as_ptr());
            if matching.is_null() {
                return Err(SmcError::Unavailable("IOServiceMatching".into()));
            }
            IOServiceGetMatchingService(0, matching)
        };
        if service == 0 {
            return Err(SmcError::Unavailable("pas de service AppleSMC".into()));
        }
        let mut connection: MachPort = 0;
        // SAFETY: `service` est un objet IOKit valide obtenu ci-dessus, `connection` est un
        // pointeur vers une variable locale ; le service est relâché juste après l'ouverture.
        let status = unsafe {
            let status = IOServiceOpen(service, mach_task_self_, 0, &mut connection);
            IOObjectRelease(service);
            status
        };
        if status != 0 {
            return Err(SmcError::Unavailable(format!(
                "IOServiceOpen : {status:#x}"
            )));
        }
        Ok(Self { connection })
    }

    fn call(&self, input: &KeyData) -> Result<KeyData, SmcError> {
        let mut output = KeyData::default();
        let mut size = std::mem::size_of::<KeyData>();
        // SAFETY: entrée et sortie sont des structures `repr(C)` de 80 octets, la taille
        // passée est exactement la leur ; la connexion est ouverte tant que `self` vit.
        let status = unsafe {
            IOConnectCallStructMethod(
                self.connection,
                KERNEL_INDEX_SMC,
                std::ptr::from_ref(input).cast(),
                std::mem::size_of::<KeyData>(),
                std::ptr::from_mut(&mut output).cast(),
                &mut size,
            )
        };
        if status != 0 {
            return Err(SmcError::Io(format!(
                "IOConnectCallStructMethod : {status:#x}"
            )));
        }
        if output.result != 0 {
            return Err(SmcError::Key(output.result));
        }
        Ok(output)
    }

    fn info(&self, key: [u8; 4]) -> Result<KeyInfo, SmcError> {
        let input = KeyData {
            key: u32::from_be_bytes(key),
            data8: CMD_READ_KEYINFO,
            ..KeyData::default()
        };
        Ok(self.call(&input)?.key_info)
    }
}

impl Smc for AppleSmc {
    fn read(&mut self, key: [u8; 4]) -> Result<(String, Vec<u8>), SmcError> {
        let info = self.info(key)?;
        let size = (info.data_size as usize).min(32);
        let input = KeyData {
            key: u32::from_be_bytes(key),
            key_info: info,
            data8: CMD_READ_BYTES,
            ..KeyData::default()
        };
        let output = self.call(&input)?;
        let kind = String::from_utf8_lossy(&info.data_type.to_be_bytes()).into_owned();
        Ok((kind, output.bytes[..size].to_vec()))
    }

    fn write(&mut self, key: [u8; 4], bytes: &[u8]) -> Result<(), SmcError> {
        let info = self.info(key)?;
        if info.data_size as usize != bytes.len() {
            return Err(SmcError::Size {
                expected: info.data_size as usize,
                got: bytes.len(),
            });
        }
        let mut input = KeyData {
            key: u32::from_be_bytes(key),
            key_info: info,
            data8: CMD_WRITE_BYTES,
            ..KeyData::default()
        };
        input.bytes[..bytes.len()].copy_from_slice(bytes);
        self.call(&input).map(|_| ())
    }
}

impl Drop for AppleSmc {
    fn drop(&mut self) {
        // SAFETY: la connexion a été ouverte par IOServiceOpen et n'est fermée qu'ici.
        unsafe {
            IOServiceClose(self.connection);
        }
    }
}
