//! Desktop shortcut to this program, made through the Windows shell (IShellLink).

use std::ffi::c_void;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use windows_sys::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows_sys::Win32::UI::Shell::{FOLDERID_Desktop, SHGetKnownFolderPath};
use windows_sys::core::{GUID, HRESULT};

const NAME: &str = "Streaming Games.lnk";

const CLSID_SHELL_LINK: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
const IID_SHELL_LINK_W: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
const IID_PERSIST_FILE: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);

// Places in the function tables of the COM interfaces (fixed by Windows).
const QUERY_INTERFACE: usize = 0;
const RELEASE: usize = 2;
const LINK_SET_WORKING_DIRECTORY: usize = 9;
const LINK_SET_PATH: usize = 20;
const FILE_SAVE: usize = 6;

/// The shortcut on this user's desktop (also when OneDrive moved the desktop).
fn path() -> Option<PathBuf> {
    // For testing without touching the real desktop.
    if let Some(dir) = std::env::var_os("SG_DESKTOP") {
        return Some(PathBuf::from(dir).join(NAME));
    }
    unsafe {
        let mut p: *mut u16 = null_mut();
        let hr = SHGetKnownFolderPath(&FOLDERID_Desktop, 0, null_mut(), &mut p);
        let dir = (hr >= 0 && !p.is_null()).then(|| {
            let len = (0..).take_while(|&i| *p.add(i) != 0).count();
            PathBuf::from(std::ffi::OsString::from_wide(std::slice::from_raw_parts(p, len)))
        });
        CoTaskMemFree(p as *const c_void);
        dir.map(|d| d.join(NAME))
    }
}

pub fn exists() -> bool {
    path().is_some_and(|p| p.exists())
}

/// Makes the shortcut, or points an existing one to this copy of the program.
pub fn create() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let link = path().ok_or("desktop folder not found")?;
    // On its own thread, so the COM setup can't clash with the window's.
    std::thread::spawn(move || unsafe { save(&exe, &link) }).join().map_err(|_| "unexpected error".to_string())?
}

fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain([0]).collect()
}

fn check(hr: HRESULT) -> Result<(), String> {
    if hr < 0 { Err(format!("Windows error 0x{hr:08X}")) } else { Ok(()) }
}

/// Function number `i` of a COM object.
unsafe fn method(obj: *mut c_void, i: usize) -> *const c_void {
    unsafe { *(*(obj as *const *const *const c_void)).add(i) }
}

/// COM object that is released when it goes out of scope.
struct Com(*mut c_void);

impl Drop for Com {
    fn drop(&mut self) {
        unsafe {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(method(self.0, RELEASE));
            release(self.0);
        }
    }
}

unsafe fn save(exe: &Path, link: &Path) -> Result<(), String> {
    unsafe {
        check(CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32))?;
        let result = save_link(exe, link);
        CoUninitialize();
        result
    }
}

unsafe fn save_link(exe: &Path, link: &Path) -> Result<(), String> {
    type SetText = unsafe extern "system" fn(*mut c_void, *const u16) -> HRESULT;
    type Query = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
    type Save = unsafe extern "system" fn(*mut c_void, *const u16, i32) -> HRESULT;
    unsafe {
        let mut p = null_mut();
        check(CoCreateInstance(&CLSID_SHELL_LINK, null_mut(), CLSCTX_INPROC_SERVER, &IID_SHELL_LINK_W, &mut p))?;
        let shell = Com(p);
        let set_path: SetText = std::mem::transmute(method(shell.0, LINK_SET_PATH));
        check(set_path(shell.0, wide(exe).as_ptr()))?;
        if let Some(dir) = exe.parent() {
            let set_dir: SetText = std::mem::transmute(method(shell.0, LINK_SET_WORKING_DIRECTORY));
            check(set_dir(shell.0, wide(dir).as_ptr()))?;
        }
        let mut p = null_mut();
        let query: Query = std::mem::transmute(method(shell.0, QUERY_INTERFACE));
        check(query(shell.0, &IID_PERSIST_FILE, &mut p))?;
        let file = Com(p);
        let save: Save = std::mem::transmute(method(file.0, FILE_SAVE));
        check(save(file.0, wide(link).as_ptr(), 1))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn makes_a_shortcut() {
        let link = std::env::temp_dir().join(format!("sg-shortcut-test-{} ñ.lnk", std::process::id()));
        let exe = std::env::current_exe().unwrap();
        let (e, l) = (exe.clone(), link.clone());
        std::thread::spawn(move || unsafe { super::save(&e, &l) }).join().unwrap().unwrap();
        let bytes = std::fs::read(&link).unwrap();
        std::fs::remove_file(&link).unwrap();
        // The program's path is in the file as UTF-16.
        let name: Vec<u8> = exe.file_name().unwrap().to_str().unwrap().encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        assert!(bytes.windows(name.len()).any(|w| w == name));
    }
}
