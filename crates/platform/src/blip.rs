use crate::util::text;
use smooth_core::blip::{send_command, FAMILY};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const FIRST: u32 = 1;
const LAST: u32 = 0x7FFF;

/// Let Blip ask who gets the files. If its entry opens a list of devices, Smooth chooses from it while the command objects remain alive.
/// It is no error if nobody is chosen.
///
/// This loads whatever other programs have added to the menu of a file. So it belongs in a process of its own, which ends
/// right after and takes all of that with it.
pub fn choose(files: &[String], at: (i32, i32), select: impl FnOnce(&[String]) -> Result<Option<usize>>) -> Result<()> {
    unsafe {
        OleInitialize(None)?;
        let selection = items(files)?;
        let owner = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, at.0, at.1, 0, 0, None, None, None, None)?;
        if let Some(command) = packaged_command() {
            let state = command.GetState(&selection, true)?;
            if state & (ECS_DISABLED.0 | ECS_HIDDEN.0) as u32 != 0 {
                return Err(E_FAIL.into());
            }
            let command = if command.GetFlags()? & ECF_HASSUBCOMMANDS.0 as u32 != 0 {
                let Some(choice) = pick(&command, &selection, select)? else { return Ok(()) };
                choice
            } else {
                command
            };
            crate::wins::let_forward();
            return command.Invoke(&selection, None);
        }
        let menu: IContextMenu = selection.BindToHandler(None, &BHID_SFUIObject)?;
        let all = CreatePopupMenu()?;
        menu.QueryContextMenu(all, 0, FIRST, LAST, CMF_NORMAL | CMF_SYNCCASCADEMENU).ok()?;
        let entry = single_blip_entry(all).ok_or(Error::new(E_FAIL, "Blip has no entry in the menu of these files"))?;

        let mut id = entry.id;
        if !entry.submenu.is_invalid() {
            // Some fill it only when it is about to open.
            if let Ok(m) = menu.cast::<IContextMenu2>() {
                let _ = m.HandleMenuMsg(WM_INITMENUPOPUP, WPARAM(entry.submenu.0 as usize), LPARAM(entry.index as isize));
            }
            if GetMenuItemCount(Some(entry.submenu)) < 1 {
                return Err(Error::new(E_FAIL, "Blip lists no devices"));
            }
            let mut names = Vec::new();
            let mut ids = Vec::new();
            for i in 0..GetMenuItemCount(Some(entry.submenu)) as u32 {
                let item = GetMenuItemID(entry.submenu, i as i32);
                let mut buf = [0u16; 260];
                if (FIRST..=LAST).contains(&item)
                    && GetMenuState(entry.submenu, i, MF_BYPOSITION) & (MF_DISABLED.0 | MF_GRAYED.0) == 0
                    && GetMenuStringW(entry.submenu, i, Some(&mut buf), MF_BYPOSITION) > 0
                {
                    names.push(text(&buf).replace('&', ""));
                    ids.push(item);
                }
            }
            if names.is_empty() {
                return Err(E_FAIL.into());
            }
            let Some(i) = select(&names)? else { return Ok(()) };
            id = *ids.get(i).ok_or(E_INVALIDARG)?;
        }
        if !(FIRST..=LAST).contains(&id) {
            return Err(E_UNEXPECTED.into());
        }
        crate::wins::let_forward();
        menu.InvokeCommand(&CMINVOKECOMMANDINFO {
            cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
            // This process does not wait for what is still under way when it returns.
            fMask: SEE_MASK_NOASYNC,
            hwnd: owner,
            lpVerb: PCSTR((id - FIRST) as usize as *const u8),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        })
    }
}

fn pick(command: &IExplorerCommand, files: &IShellItemArray, select: impl FnOnce(&[String]) -> Result<Option<usize>>) -> Result<Option<IExplorerCommand>> {
    unsafe {
        let list = command.EnumSubCommands()?;
        let mut names = Vec::new();
        let mut choices = Vec::new();
        loop {
            let mut next = [None];
            list.Next(&mut next, None).ok()?;
            let Some(choice) = next[0].take() else { break };
            if choice.GetFlags()? & (ECF_HASSUBCOMMANDS.0 | ECF_ISSEPARATOR.0) as u32 != 0 || choice.GetState(files, true)? & (ECS_DISABLED.0 | ECS_HIDDEN.0) as u32 != 0 {
                continue;
            }
            let label = crate::util::take(choice.GetTitle(files)?);
            choices.push(choice);
            names.push(label);
        }
        if choices.is_empty() {
            return Err(E_FAIL.into());
        }
        Ok(select(&names)?.and_then(|i| choices.get(i).cloned()))
    }
}

unsafe fn items(files: &[String]) -> Result<IShellItemArray> {
    unsafe {
        let ids: Vec<_> = files.iter().map(|f| ILCreateFromPathW(&HSTRING::from(f)) as *const Common::ITEMIDLIST).collect();
        let all = if ids.is_empty() || ids.iter().any(|p| p.is_null()) { Err(ERROR_FILE_NOT_FOUND.into()) } else { SHCreateShellItemArrayFromIDLists(&ids) };
        ids.iter().filter(|p| !p.is_null()).for_each(|p| ILFree(Some(*p)));
        all
    }
}

struct Entry {
    index: u32,
    id: u32,
    submenu: HMENU,
}

unsafe fn single_blip_entry(menu: HMENU) -> Option<Entry> {
    let mut matches = (0..unsafe { GetMenuItemCount(Some(menu)) }.max(0) as u32).filter_map(|i| {
        let mut words = [0u16; 260];
        let mut e = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_STRING | MIIM_ID | MIIM_SUBMENU | MIIM_STATE,
            dwTypeData: PWSTR(words.as_mut_ptr()),
            cch: words.len() as u32,
            ..Default::default()
        };
        unsafe { GetMenuItemInfoW(menu, i, true, &mut e) }.ok()?;
        (e.fState.0 & MFS_DISABLED.0 == 0 && send_command(&text(&words))).then_some(Entry { index: i, id: e.wID, submenu: e.hSubMenu })
    });
    matches.next().filter(|_| matches.next().is_none())
}

fn packaged_command() -> Option<IExplorerCommand> {
    use windows::Management::Deployment::PackageManager;
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER};
    let packages = PackageManager::new().ok()?.FindPackagesByUserSecurityIdPackageFamilyName(&HSTRING::new(), &HSTRING::from(FAMILY)).ok()?;
    let folder = packages.into_iter().next()?.InstalledPath().ok()?;
    let xml = crate::util::read(std::path::Path::new(&folder.to_string()).join("AppxManifest.xml"))?;
    let class = explorer_class(&xml)?;
    unsafe { CoCreateInstance(&class, None, CLSCTX_LOCAL_SERVER | CLSCTX_INPROC_SERVER).ok() }
}

fn explorer_class(xml: &str) -> Option<GUID> {
    let doc = windows::Data::Xml::Dom::XmlDocument::new().ok()?;
    doc.LoadXml(&HSTRING::from(xml.trim_start_matches('\u{feff}'))).ok()?;
    let verbs = doc.SelectNodes(h!("//*[@Category='windows.fileExplorerContextMenus']//*[local-name()='Verb']/@Clsid")).ok()?;
    let mut found = None;
    for i in 0..verbs.Length().ok()? {
        let id = crate::apps::class(&verbs.Item(i).ok()?.InnerText().ok()?.to_string())?;
        if found.is_some_and(|old| old != id) {
            return None;
        }
        found = Some(id);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_and_folders_must_agree_on_the_command() {
        unsafe { OleInitialize(None).unwrap() };
        let one = "01234567-89ab-cdef-0123-456789abcdef";
        let manifest = |other: &str| format!(r#"<Extension xmlns:d="urn:test" Category="windows.fileExplorerContextMenus"><d:Verb Clsid="{one}"/><d:Verb Clsid="{other}"/></Extension>"#);
        assert_eq!(explorer_class(&manifest(one)), crate::apps::class(one));
        assert_eq!(explorer_class(&format!("\u{feff}{}", manifest(one))), crate::apps::class(one));
        assert!(explorer_class(&manifest("01234567-89ab-cdef-0123-456789abcdee")).is_none());
        assert!(explorer_class("<Package/>").is_none());
    }

    #[test]
    fn its_entry_is_found_among_the_others() {
        unsafe {
            let (menu, devices) = (CreatePopupMenu().unwrap(), CreatePopupMenu().unwrap());
            AppendMenuW(menu, MF_STRING, 1, w!("Add to \"blip.7z\"")).unwrap();
            AppendMenuW(menu, MF_STRING | MF_GRAYED, 2, w!("Blip")).unwrap();
            assert!(single_blip_entry(menu).is_none());
            AppendMenuW(menu, MF_POPUP, devices.0 as usize, w!("&Blip")).unwrap();
            assert_eq!(single_blip_entry(menu).map(|entry| (entry.index, entry.submenu)), Some((2, devices)));
            AppendMenuW(menu, MF_STRING, 3, w!("Send with Blip")).unwrap();
            assert!(single_blip_entry(menu).is_none());
            let _ = DestroyMenu(menu);
        }
    }

    #[test]
    fn a_file_that_is_gone_stops_all_of_them() {
        let here = std::env::current_exe().unwrap().to_string_lossy().into_owned();
        unsafe {
            OleInitialize(None).unwrap();
            assert!(items(&[]).is_err());
            assert!(items(&[here.clone(), format!("{here}.gone")]).is_err());
            assert!(items(&[here]).is_ok());
        }
    }
}
