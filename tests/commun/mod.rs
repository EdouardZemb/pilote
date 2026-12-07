//! Le module commun des essais de bout en bout : leurs dossiers et leurs profils jetables,
//! l'application d'essai et ses copies, le teneur du verrou des gestes, `pilote` et les deux
//! shells, `pilote` sous un jeton restreint ou abaissé, tiré de celui des essais, et les lectures
//! du bureau dont les essais jugent : le focus, les fenêtres, leurs rectangles, le pointeur, une
//! capture relue, le niveau d'intégrité d'un processus, et les enfants d'une fenêtre dans
//! l'automatisation ;
//! et deux réglages du poste posés le temps d'un essai, Verr. Maj et les boutons de la souris
//! inversés. Ces essais pilotent le bureau, et seule
//! la CI les lance (`CLAUDE.md`) : chaque fonction publique, sauf `exiger_la_ci` elle-même, et
//! chaque constructeur commencent par `exiger_la_ci`. Chaque processus lancé reçoit
//! un profil jetable à lui. C'est le seul fichier d'essai qui lance un processus, ce que
//! `tests/statique.rs` garde.

#![cfg(windows)]
#![allow(
    dead_code,
    reason = "chaque fichier d'essai n'emploie qu'une partie du module commun"
)]

use pilote::domaine::processus::Processus;
use pilote::domaine::processus::arbre;
use pilote::domaine::refus::AUMID_PARAMETRES;
use pilote::domaine::refus::CLASSE_CADRE;
use std::ffi::OsStr;
use std::ffi::OsString;
use std::fs;
use std::fs::File;
use std::io::BufReader;
use std::io::Write;
use std::iter::Peekable;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::path::PathBuf;
use std::process::Child;
use std::process::Command;
use std::process::Stdio;
use std::str::Chars;
use std::sync::atomic::AtomicU32;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;
use std::time::Instant;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Foundation::ERROR_NO_MORE_FILES;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Foundation::HANDLE_FLAG_INHERIT;
use windows::Win32::Foundation::HWND;
use windows::Win32::Foundation::LPARAM;
use windows::Win32::Foundation::POINT;
use windows::Win32::Foundation::RECT;
use windows::Win32::Foundation::SetHandleInformation;
use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::Foundation::WPARAM;
use windows::Win32::Graphics::Dwm::DWMWA_EXTENDED_FRAME_BOUNDS;
use windows::Win32::Graphics::Dwm::DwmGetWindowAttribute;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::Security::CheckTokenMembership;
use windows::Win32::Security::CreateRestrictedToken;
use windows::Win32::Security::CreateWellKnownSid;
use windows::Win32::Security::DISABLE_MAX_PRIVILEGE;
use windows::Win32::Security::DuplicateTokenEx;
use windows::Win32::Security::GetLengthSid;
use windows::Win32::Security::GetSidSubAuthority;
use windows::Win32::Security::GetSidSubAuthorityCount;
use windows::Win32::Security::GetTokenInformation;
use windows::Win32::Security::IsValidSid;
use windows::Win32::Security::PSID;
use windows::Win32::Security::SECURITY_MAX_SID_SIZE;
use windows::Win32::Security::SID_AND_ATTRIBUTES;
use windows::Win32::Security::SecurityIdentification;
use windows::Win32::Security::SecurityImpersonation;
use windows::Win32::Security::SetTokenInformation;
use windows::Win32::Security::TOKEN_ACCESS_MASK;
use windows::Win32::Security::TOKEN_ADJUST_DEFAULT;
use windows::Win32::Security::TOKEN_ASSIGN_PRIMARY;
use windows::Win32::Security::TOKEN_DUPLICATE;
use windows::Win32::Security::TOKEN_MANDATORY_LABEL;
use windows::Win32::Security::TOKEN_QUERY;
use windows::Win32::Security::TokenImpersonation;
use windows::Win32::Security::TokenIntegrityLevel;
use windows::Win32::Security::TokenPrimary;
use windows::Win32::Security::WELL_KNOWN_SID_TYPE;
use windows::Win32::Security::WinBuiltinAdministratorsSid;
use windows::Win32::Security::WinMediumLabelSid;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::CLSCTX_INPROC_SERVER;
use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;
use windows::Win32::System::Com::COINIT_MULTITHREADED;
use windows::Win32::System::Com::CoCreateInstance;
use windows::Win32::System::Com::CoInitializeEx;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Com::CoUninitialize;
use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Diagnostics::ToolHelp::CreateToolhelp32Snapshot;
use windows::Win32::System::Diagnostics::ToolHelp::PROCESSENTRY32W;
use windows::Win32::System::Diagnostics::ToolHelp::Process32FirstW;
use windows::Win32::System::Diagnostics::ToolHelp::Process32NextW;
use windows::Win32::System::Diagnostics::ToolHelp::TH32CS_SNAPPROCESS;
use windows::Win32::System::Threading::CREATE_UNICODE_ENVIRONMENT;
use windows::Win32::System::Threading::CreateProcessAsUserW;
use windows::Win32::System::Threading::DETACHED_PROCESS;
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::System::Threading::GetExitCodeProcess;
use windows::Win32::System::Threading::GetProcessTimes;
use windows::Win32::System::Threading::OpenMutexW;
use windows::Win32::System::Threading::OpenProcess;
use windows::Win32::System::Threading::OpenProcessToken;
use windows::Win32::System::Threading::PROCESS_INFORMATION;
use windows::Win32::System::Threading::PROCESS_NAME_WIN32;
use windows::Win32::System::Threading::PROCESS_QUERY_LIMITED_INFORMATION;
use windows::Win32::System::Threading::QueryFullProcessImageNameW;
use windows::Win32::System::Threading::STARTF_USESTDHANDLES;
use windows::Win32::System::Threading::STARTUPINFOW;
use windows::Win32::System::Threading::SYNCHRONIZATION_SYNCHRONIZE;
use windows::Win32::System::Threading::TerminateProcess;
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::Win32::UI::Accessibility::CUIAutomation8;
use windows::Win32::UI::Accessibility::IUIAutomation;
use windows::Win32::UI::Accessibility::IUIAutomationElement;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
use windows::Win32::UI::Input::KeyboardAndMouse::INPUT;
use windows::Win32::UI::Input::KeyboardAndMouse::INPUT_0;
use windows::Win32::UI::Input::KeyboardAndMouse::INPUT_KEYBOARD;
use windows::Win32::UI::Input::KeyboardAndMouse::KEYBD_EVENT_FLAGS;
use windows::Win32::UI::Input::KeyboardAndMouse::KEYBDINPUT;
use windows::Win32::UI::Input::KeyboardAndMouse::KEYEVENTF_KEYUP;
use windows::Win32::UI::Input::KeyboardAndMouse::SendInput;
use windows::Win32::UI::Input::KeyboardAndMouse::SwapMouseButton;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_CAPITAL;
use windows::Win32::UI::Input::KeyboardAndMouse::VkKeyScanExW;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::PropertiesSystem::SHGetPropertyStoreForWindow;
use windows::Win32::UI::WindowsAndMessaging::EnumChildWindows;
use windows::Win32::UI::WindowsAndMessaging::EnumWindows;
use windows::Win32::UI::WindowsAndMessaging::GA_ROOT;
use windows::Win32::UI::WindowsAndMessaging::GUITHREADINFO;
use windows::Win32::UI::WindowsAndMessaging::GW_OWNER;
use windows::Win32::UI::WindowsAndMessaging::GetAncestor;
use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use windows::Win32::UI::WindowsAndMessaging::GetGUIThreadInfo;
use windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics;
use windows::Win32::UI::WindowsAndMessaging::GetWindow;
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
use windows::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW;
use windows::Win32::UI::WindowsAndMessaging::GetWindowTextW;
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
use windows::Win32::UI::WindowsAndMessaging::IsIconic;
use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::Win32::UI::WindowsAndMessaging::SM_CXVIRTUALSCREEN;
use windows::Win32::UI::WindowsAndMessaging::SM_CYVIRTUALSCREEN;
use windows::Win32::UI::WindowsAndMessaging::SM_SWAPBUTTON;
use windows::Win32::UI::WindowsAndMessaging::SM_XVIRTUALSCREEN;
use windows::Win32::UI::WindowsAndMessaging::SM_YVIRTUALSCREEN;
use windows::Win32::UI::WindowsAndMessaging::SW_MINIMIZE;
use windows::Win32::UI::WindowsAndMessaging::ShowWindow;
use windows::Win32::UI::WindowsAndMessaging::WM_CLOSE;
use windows::Win32::UI::WindowsAndMessaging::WindowFromPoint;
use windows::core::BOOL;
use windows::core::PCWSTR;
use windows::core::PWSTR;
use windows::core::w;

/// Le pas des sondages.
const PAS: Duration = Duration::from_millis(50);

/// Le plus long qu'un événement ou un état attendu met à paraître.
pub const DELAI: Duration = Duration::from_secs(5);

/// Le temps laissé aux événements pour arriver, avant de juger qu'aucun ne paraît, ou de lire la
/// dernière valeur reçue.
pub const CALME: Duration = Duration::from_millis(500);

/// Le plus long qu'une application d'essai met à dire `pret`.
const PRET_MAX: Duration = Duration::from_secs(20);

/// Le plus long que le teneur met à dire `verrou pris`.
const VERROU_MAX: Duration = Duration::from_secs(10);

/// Le plus long que la fenêtre focalisée met à passer dans la WebView2, après l'activation.
const FOCUS_MAX: Duration = Duration::from_secs(2);

/// Le plus long que Verr. Maj met à changer d'état.
const VERR_MAJ_MAX: Duration = Duration::from_secs(2);

/// La disposition française (France), et ce qu'y donne `VkKeyScanExW` : `@` sur AltGr et 0
/// (l'état 6, la touche 0x30), `/` sur Maj et `:` (l'état 1, la touche 0xBF).
const HKL_FRANCAIS: usize = 0x040C_040C;
const AROBASE_FRANCAIS: i16 = 0x0630;
const BARRE_FRANCAISE: i16 = 0x01BF;

/// Le processus de la WebView2, dont le fil porte la fenêtre focalisée de l'application d'essai.
const WEBVIEW2: &str = "msedgewebview2.exe";

/// L'exécutable des Paramètres, qu'un enfant du cadre porte tant que le cadre n'est pas réduit.
const PARAMETRES: &str = "SystemSettings.exe";

/// Le message qui dit que l'application d'essai n'est pas construite.
const APPLI_MANQUE: &str = "appli-essai.exe manque à côté de pilote : cargo build -p appli-essai";

/// Le rang de chaque dossier jetable, qui rend chacun unique dans les essais d'un même processus.
static RANG: AtomicU32 = AtomicU32::new(0);

/// Panique si `GITHUB_ACTIONS` ne vaut pas `true` : ces essais pilotent le bureau, et seule la CI
/// les lance, jamais le poste.
pub fn exiger_la_ci() {
    let ci = std::env::var("GITHUB_ACTIONS").is_ok_and(|valeur| valeur == "true");
    assert!(
        ci,
        "GITHUB_ACTIONS ne vaut pas « true » : ces essais pilotent le bureau, seule la CI les lance"
    );
}

/// Un dossier neuf, `%RUNNER_TEMP%\pilote-essais\<nom>-<pid>-<n>`, `<pid>` celui des essais et
/// `<n>` le rang de l'appel : vidé s'il existait, puis créé. Quand un essai échoue ou que le job est
/// annulé, l'étape de dépôt de la CI emporte les fichiers de diagnostic de chaque dossier :
/// `evenements.txt`, `verrou.txt`, `erreur.txt`, `activer.txt`, `restreint-sortie.txt`,
/// `restreint-erreur.txt`, les captures (`*.png`, à la racine du dossier) et le journal de
/// `pilote`. Un fichier de diagnostic neuf ne part que si cette étape le nomme.
pub fn dossier_jetable(nom: &str) -> PathBuf {
    exiger_la_ci();
    let racine = std::env::var_os("RUNNER_TEMP").expect("RUNNER_TEMP manque");
    let rang = RANG.fetch_add(1, Ordering::Relaxed);
    let dossier = PathBuf::from(racine)
        .join("pilote-essais")
        .join(format!("{nom}-{}-{rang}", std::process::id()));
    if dossier.exists() {
        fs::remove_dir_all(&dossier).unwrap_or_else(|e| panic!("{} : {e}", dossier.display()));
    }
    fs::create_dir_all(&dossier).unwrap_or_else(|e| panic!("{} : {e}", dossier.display()));
    dossier
}

/// Un profil jetable : `racine` tient lieu de `USERPROFILE`, avec ses dossiers `AppData\Roaming`,
/// `AppData\Local` et `Temp`.
pub struct Profil {
    pub racine: PathBuf,
}

impl Profil {
    /// Un profil neuf, dans un dossier jetable nommé d'après `nom`.
    pub fn neuf(nom: &str) -> Profil {
        exiger_la_ci();
        let racine = dossier_jetable(nom);
        for dossier in [r"AppData\Roaming", r"AppData\Local", "Temp"] {
            let chemin = racine.join(dossier);
            fs::create_dir_all(&chemin).unwrap_or_else(|e| panic!("{} : {e}", chemin.display()));
        }
        Profil { racine }
    }

    /// Les variables d'un processus lancé dans ce profil : `USERPROFILE`, `APPDATA`,
    /// `LOCALAPPDATA`, `TEMP` et `TMP`, puis `PATH`, qui commence par le dossier de `pilote`, où se
    /// trouve aussi `appli-essai.exe`.
    pub fn variables(&self) -> Vec<(&'static str, OsString)> {
        exiger_la_ci();
        let temp = self.racine.join("Temp").into_os_string();
        let mut chemins = dossier_de_pilote().into_os_string();
        if let Some(ancien) = std::env::var_os("PATH") {
            chemins.push(";");
            chemins.push(ancien);
        }
        vec![
            ("USERPROFILE", self.racine.clone().into_os_string()),
            (
                "APPDATA",
                self.racine.join(r"AppData\Roaming").into_os_string(),
            ),
            (
                "LOCALAPPDATA",
                self.racine.join(r"AppData\Local").into_os_string(),
            ),
            ("TEMP", temp.clone()),
            ("TMP", temp),
            ("PATH", chemins),
        ]
    }
}

/// Le dossier de `pilote`, où cargo construit aussi `appli-essai.exe`.
fn dossier_de_pilote() -> PathBuf {
    Path::new(env!("CARGO_BIN_EXE_pilote"))
        .parent()
        .expect("le dossier de pilote")
        .to_path_buf()
}

/// `appli-essai.exe`, à côté de `pilote` ; panique s'il manque.
fn appli_essai() -> PathBuf {
    let exe = dossier_de_pilote().join("appli-essai.exe");
    assert!(exe.is_file(), "{APPLI_MANQUE}");
    exe
}

/// La sortie d'erreur d'un processus lancé dans `profil` : le fichier `erreur.txt` de sa racine,
/// que l'étape de dépôt emporte.
fn fichier_d_erreur(profil: &Profil) -> Stdio {
    let chemin = profil.racine.join("erreur.txt");
    File::create(&chemin)
        .map(Stdio::from)
        .unwrap_or_else(|e| panic!("{} : {e}", chemin.display()))
}

/// Vrai si `critere` devient vrai avant `delai`, sondé tout de suite, puis toutes les 50 ms, puis
/// une dernière fois à la borne.
pub fn sonder(delai: Duration, critere: impl FnMut() -> bool) -> bool {
    exiger_la_ci();
    sonder_sans_exiger(delai, critere)
}

/// Le sondage de `sonder`, sans `exiger_la_ci` : un `Drop` s'en sert, qui ne doit jamais paniquer.
fn sonder_sans_exiger(delai: Duration, mut critere: impl FnMut() -> bool) -> bool {
    let debut = Instant::now();
    loop {
        if critere() {
            return true;
        }
        if debut.elapsed() >= delai {
            return false;
        }
        thread::sleep(PAS);
    }
}

/// Une application d'essai lancée : son nom de processus, sans `.exe`, son PID et son fichier
/// d'événements. Elle tourne dans son propre profil, et `Drop` la tue puis l'attend.
pub struct Appli {
    pub nom: String,
    pub pid: u32,
    pub evenements: PathBuf,
    enfant: Child,
    profil: Profil,
}

impl Appli {
    /// Vrai si une ligne du fichier d'événements contient `motif` avant `delai`, sondé toutes les
    /// 50 ms.
    pub fn attendre(&self, motif: &str, delai: Duration) -> bool {
        exiger_la_ci();
        sonder(delai, || self.lignes().iter().any(|l| l.contains(motif)))
    }

    /// Les lignes du fichier d'événements, telles qu'elles sont maintenant ; aucune s'il n'existe
    /// pas encore.
    pub fn lignes(&self) -> Vec<String> {
        exiger_la_ci();
        fs::read(&self.evenements)
            .map(|octets| {
                String::from_utf8_lossy(&octets)
                    .lines()
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Les événements de la page et ceux de la boucle (`touche-fenetre`), dans l'ordre du fichier
    /// `evenements` : chaque ligne `<titre>\t<JSON>`, lue maintenant.
    pub fn lire_evenements(&self) -> Vec<Evenement> {
        exiger_la_ci();
        self.lignes()
            .iter()
            .filter_map(|l| Evenement::lire(l))
            .collect()
    }

    /// La valeur de la dernière saisie de l'élément `id`, s'il en a reçu une.
    pub fn derniere_saisie(&self, id: &str) -> Option<String> {
        exiger_la_ci();
        self.lire_evenements()
            .into_iter()
            .rev()
            .find(|e| e.genre == "saisie" && e.id == id)
            .map(|e| e.valeur)
    }
}

impl Drop for Appli {
    fn drop(&mut self) {
        let _ = self.enfant.kill();
        let _ = self.enfant.wait();
    }
}

/// Lance l'application d'essai sous le nom de processus `nom` : `appli-essai` telle quelle, tout
/// autre nom par une copie `<nom>.exe` dans son profil. Elle reçoit le dossier de sa WebView2 et
/// son fichier d'événements dans ce profil, puis `options`. Panique si `appli-essai.exe` manque, ou
/// si la ligne `pret` ne paraît pas en 20 s, avec les lignes lues.
pub fn lancer_appli(nom: &str, options: &[&str]) -> Appli {
    exiger_la_ci();
    let source = appli_essai();
    let profil = Profil::neuf(nom);
    let exe = if nom == "appli-essai" {
        source
    } else {
        let copie = profil.racine.join(format!("{nom}.exe"));
        fs::copy(&source, &copie).unwrap_or_else(|e| panic!("{} : {e}", copie.display()));
        copie
    };
    let evenements = profil.racine.join("evenements.txt");
    let enfant = Command::new(&exe)
        .arg(profil.racine.join("webview2"))
        .arg(&evenements)
        .args(options)
        .envs(profil.variables())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(fichier_d_erreur(&profil))
        .spawn()
        .unwrap_or_else(|e| panic!("lancement de {} : {e}", exe.display()));
    let appli = Appli {
        nom: nom.to_string(),
        pid: enfant.id(),
        evenements,
        enfant,
        profil,
    };
    assert!(
        appli.attendre("\"genre\":\"pret\"", PRET_MAX),
        "{nom} n'a pas dit « pret » en 20 s ({}) ; lignes lues : {:?}",
        appli.profil.racine.display(),
        appli.lignes()
    );
    appli
}

/// Un événement, lu d'une ligne du fichier d'événements : le titre de sa fenêtre, puis les champs
/// de son JSON, chacun vide s'il manque. La page dit ses `touche`, `saisie`, `focus`, `clic`,
/// `double`, `droit`, `change` (son `etat` vaut `true` ou `false`, et tout élément qui change en
/// écrit un : qui le lit regarde son `id`), `defile` (son `valeur` est un pourcentage arrondi),
/// `fige` et `pret` ; la boucle de l'application dit `gel`, juste avant que l'hôte dorme, et
/// `touche-fenetre`, une touche que la fenêtre a reçue elle-même, hors de sa page, avec sa touche
/// logique dans `key` et son état dans `etat` (`enfoncee` ou `relachee`).
#[derive(Clone, Debug)]
pub struct Evenement {
    pub titre: String,
    pub genre: String,
    pub id: String,
    pub key: String,
    pub code: String,
    pub valeur: String,
    pub etat: String,
}

impl Evenement {
    /// Vrai si l'événement dit une frappe reçue : un `keydown` de la page (`touche`), une saisie,
    /// ou une touche reçue par la fenêtre hors de sa page (`touche-fenetre`). Une preuve qu'une
    /// fenêtre n'a rien reçu refuse les trois.
    pub fn est_une_frappe(&self) -> bool {
        exiger_la_ci();
        matches!(self.genre.as_str(), "touche" | "saisie" | "touche-fenetre")
    }

    /// L'événement que dit `ligne`, `<titre>\t<JSON>` ; `None` pour une ligne d'une autre forme
    /// (`vole`, `vol manqué`, `verrou pris`).
    fn lire(ligne: &str) -> Option<Evenement> {
        let (titre, json) = ligne.split_once('\t')?;
        let champs = objet_plat(json)?;
        let champ = |cle: &str| {
            champs
                .iter()
                .find(|(c, _)| c == cle)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };
        Some(Evenement {
            titre: titre.to_string(),
            genre: champ("genre"),
            id: champ("id"),
            key: champ("key"),
            code: champ("code"),
            valeur: champ("valeur"),
            etat: champ("etat"),
        })
    }
}

/// Les champs d'un objet JSON plat et sans blancs, `{"clé":valeur,…}`, tel que l'écrit
/// `JSON.stringify`, dans l'ordre : chaque valeur est une chaîne, décodée, ou un littéral (`true`,
/// `false`, un nombre), tel quel. `None` pour tout autre texte.
fn objet_plat(json: &str) -> Option<Vec<(String, String)>> {
    let mut lu = json.chars().peekable();
    let mut champs = Vec::new();
    if lu.next()? != '{' {
        return None;
    }
    if lu.next_if_eq(&'}').is_some() {
        return lu.next().is_none().then_some(champs);
    }
    loop {
        if lu.next()? != '"' {
            return None;
        }
        let cle = chaine_json(&mut lu)?;
        if lu.next()? != ':' {
            return None;
        }
        let valeur = if lu.next_if_eq(&'"').is_some() {
            chaine_json(&mut lu)?
        } else {
            let mut litteral = String::new();
            while let Some(c) = lu.next_if(|c| *c != ',' && *c != '}') {
                litteral.push(c);
            }
            litteral
        };
        champs.push((cle, valeur));
        match lu.next()? {
            ',' => {}
            '}' => return lu.next().is_none().then_some(champs),
            _ => return None,
        }
    }
}

/// La chaîne JSON qui suit son guillemet ouvrant, lue jusqu'à son guillemet fermant, et décodée :
/// les échappements, `\uXXXX` compris, dont une paire de substitution forme un seul caractère.
fn chaine_json(lu: &mut Peekable<Chars>) -> Option<String> {
    let mut unites: Vec<u16> = Vec::new();
    let mut tampon = [0u16; 2];
    loop {
        let c = match lu.next()? {
            '"' => return Some(String::from_utf16_lossy(&unites)),
            '\\' => match lu.next()? {
                '"' => '"',
                '\\' => '\\',
                '/' => '/',
                'b' => '\u{8}',
                'f' => '\u{c}',
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                'u' => {
                    let chiffres = (0..4).map(|_| lu.next()).collect::<Option<String>>()?;
                    unites.push(u16::from_str_radix(&chiffres, 16).ok()?);
                    continue;
                }
                _ => return None,
            },
            c => c,
        };
        unites.extend_from_slice(c.encode_utf16(&mut tampon));
    }
}

/// Le teneur du verrou des gestes : `appli-essai --tenir-le-verrou`, son profil, et un handle de
/// `Local\pilote-gestes` ouvert par les essais. Ce handle garde le mutex en vie quand le teneur
/// meurt : abandonné, il attend `pilote`, qui le reçoit en `WAIT_ABANDONED`. `Drop` tue le teneur
/// s'il vit encore, l'attend, puis ferme le handle.
pub struct Teneur {
    enfant: Child,
    profil: Profil,
    verrou: HANDLE,
}

impl Teneur {
    /// Tue le teneur et l'attend : le verrou tombe abandonné.
    pub fn tuer(&mut self) {
        exiger_la_ci();
        let _ = self.enfant.kill();
        self.enfant.wait().expect("l'attente du teneur");
    }
}

impl Drop for Teneur {
    fn drop(&mut self) {
        if let Ok(None) = self.enfant.try_wait() {
            let _ = self.enfant.kill();
        }
        let _ = self.enfant.wait();
        if !self.verrou.is_invalid() {
            // SAFETY: le handle a été ouvert par `OpenMutexW` pour ce seul teneur, qui le ferme une
            // fois.
            let _ = unsafe { CloseHandle(self.verrou) };
        }
    }
}

/// Lance exactement `appli-essai --tenir-le-verrou <profil.racine>\verrou.txt` dans un profil neuf,
/// attend la ligne `verrou pris` dans ce fichier, 10 s au plus, par son contenu (le teneur le crée
/// vide avant de prendre le verrou), puis ouvre `Local\pilote-gestes` sans jamais l'attendre.
/// Panique, avec ce qu'il a lu, si la ligne ne paraît pas ; panique si le mutex ne s'ouvre pas.
pub fn tenir_le_verrou() -> Teneur {
    exiger_la_ci();
    let exe = appli_essai();
    let profil = Profil::neuf("teneur");
    let fichier = profil.racine.join("verrou.txt");
    let enfant = Command::new(&exe)
        .arg("--tenir-le-verrou")
        .arg(&fichier)
        .envs(profil.variables())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(fichier_d_erreur(&profil))
        .spawn()
        .unwrap_or_else(|e| panic!("lancement de {} : {e}", exe.display()));
    let mut teneur = Teneur {
        enfant,
        profil,
        verrou: HANDLE::default(),
    };
    let lire = || fs::read_to_string(&fichier).unwrap_or_default();
    let pris = sonder(VERROU_MAX, || lire().lines().any(|l| l == "verrou pris"));
    assert!(
        pris,
        "le teneur n'a pas écrit « verrou pris » en 10 s ({}) ; lu : {:?}",
        teneur.profil.racine.display(),
        lire()
    );
    // SAFETY: le nom est une constante terminée par NUL ; le handle rendu appartient au teneur, qui
    // le ferme.
    teneur.verrou = unsafe {
        OpenMutexW(
            SYNCHRONIZATION_SYNCHRONIZE,
            false,
            w!("Local\\pilote-gestes"),
        )
    }
    .unwrap_or_else(|e| panic!("OpenMutexW : {e}"));
    teneur
}

/// Ce qu'a rendu un processus : son code de sortie (-1 sans code), ses deux sorties et sa durée,
/// du lancement à la fin.
pub struct Sortie {
    pub code: i32,
    pub sortie: Vec<u8>,
    pub erreur: Vec<u8>,
    pub duree: Duration,
}

impl Sortie {
    /// La sortie d'erreur, en texte, sans son saut de ligne final.
    pub fn message(&self) -> String {
        exiger_la_ci();
        String::from_utf8_lossy(&self.erreur)
            .trim_end_matches(['\r', '\n'])
            .to_string()
    }

    /// Les lignes de la sortie standard.
    pub fn lignes(&self) -> Vec<String> {
        exiger_la_ci();
        String::from_utf8_lossy(&self.sortie)
            .lines()
            .map(String::from)
            .collect()
    }
}

/// Lance `pilote` sur `args`, dans `profil`, `entree` sur son entrée standard (rien sinon), et rend
/// ce qu'il a rendu.
pub fn pilote(profil: &Profil, args: &[&str], entree: Option<&[u8]>) -> Sortie {
    exiger_la_ci();
    let mut commande = Command::new(env!("CARGO_BIN_EXE_pilote"));
    commande.args(args).envs(profil.variables());
    executer(commande, entree)
}

/// Un shell, lancé par son chemin absolu : `Command::new` chercherait d'abord dans `System32`, où le
/// `bash.exe` de WSL répond.
pub enum Shell {
    /// `%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe`.
    Powershell51,
    /// `%ProgramFiles%\Git\bin\bash.exe`.
    GitBash,
}

/// Lance `script` par `shell`, dans `profil` (`powershell.exe -NoProfile -Command <script>`, ou
/// `bash.exe -c <script>`), et rend ce qu'il a rendu ; panique si le shell manque. Le script
/// vérifie lui-même quel shell lui répond.
pub fn shell(shell: Shell, script: &str, profil: &Profil) -> Sortie {
    exiger_la_ci();
    let (programme, options) = match shell {
        Shell::Powershell51 => (
            dossier_de_la_variable("SystemRoot")
                .join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
            &["-NoProfile", "-Command"][..],
        ),
        Shell::GitBash => (
            dossier_de_la_variable("ProgramFiles").join(r"Git\bin\bash.exe"),
            &["-c"][..],
        ),
    };
    assert!(programme.is_file(), "{} manque", programme.display());
    let mut commande = Command::new(&programme);
    commande.args(options).arg(script).envs(profil.variables());
    executer(commande, None)
}

/// Le dossier que nomme la variable d'environnement `nom` ; panique si elle manque.
fn dossier_de_la_variable(nom: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(nom).unwrap_or_else(|| panic!("{nom} manque")))
}

/// Lance `commande`, ses deux sorties recueillies, `entree` écrite puis fermée sur son entrée
/// standard (rien sinon), attend sa fin, et rend ce qu'elle a rendu.
fn executer(mut commande: Command, entree: Option<&[u8]>) -> Sortie {
    commande
        .stdin(if entree.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let debut = Instant::now();
    let mut enfant = commande
        .spawn()
        .unwrap_or_else(|e| panic!("lancement de {:?} : {e}", commande.get_program()));
    if let Some(octets) = entree {
        let mut flux = enfant.stdin.take().expect("l'entrée standard de l'enfant");
        flux.write_all(octets)
            .expect("l'écriture de l'entrée standard de l'enfant");
    }
    let fin = enfant.wait_with_output().expect("l'attente de l'enfant");
    Sortie {
        code: fin.status.code().unwrap_or(-1),
        sortie: fin.stdout,
        erreur: fin.stderr,
        duree: debut.elapsed(),
    }
}

/// La valeur de `SE_GROUP_INTEGRITY` (`windows`, `Win32_System_SystemServices`, une feature que le
/// dépôt ne prend pas) : l'attribut du `TOKEN_MANDATORY_LABEL` que reçoit
/// `SetTokenInformation(TokenIntegrityLevel)`.
const SE_GROUP_INTEGRITY: u32 = 0x20;

/// Le journal de `pilote`, sous la racine d'un profil.
pub const JOURNAL: &str = r"AppData\Local\pilote\journal.tsv";

/// Le niveau d'intégrité haut, celui des essais sur le runner : le dernier sous-identifiant de
/// S-1-16-12288.
pub const NIVEAU_HAUT: u32 = 0x3000;

/// Le niveau d'intégrité moyen, celui d'une session ordinaire, que reçoit le jeton tiré : le dernier
/// sous-identifiant de S-1-16-8192.
const NIVEAU_MOYEN: u32 = 0x2000;

/// Le plus long que `pilote` met à finir sous un jeton tiré, en millisecondes.
const RESTREINT_MAX_MS: u32 = 30_000;

/// Les droits du jeton des essais ouvert pour en tirer un autre, que le jeton tiré garde : le
/// dupliquer, l'assigner à un processus, le lire, et changer son niveau d'intégrité.
const DROITS_DU_JETON: TOKEN_ACCESS_MASK = TOKEN_ACCESS_MASK(
    TOKEN_DUPLICATE.0 | TOKEN_ASSIGN_PRIMARY.0 | TOKEN_QUERY.0 | TOKEN_ADJUST_DEFAULT.0,
);

/// Le jeton sous lequel `pilote_restreint` lance `pilote`, tiré de celui des essais (ADR-0005, « Le
/// niveau d'intégrité se juge par comparaison »).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Jeton {
    /// Un jeton fait comme le jeton filtré d'une session ordinaire : le groupe Administrateurs en
    /// refus seul, les privilèges retirés (`CreateRestrictedToken`, `DISABLE_MAX_PRIVILEGE`), puis
    /// le niveau moyen. C'est une imitation, dans la session d'ouverture des essais : le jeton
    /// filtré de l'UAC est un jeton lié, d'une autre session d'ouverture.
    Restreint,
    /// Le jeton des essais, dupliqué, au seul niveau abaissé : le groupe Administrateurs y reste
    /// actif.
    Abaisse,
}

/// Un handle de Windows, que `Drop` ferme.
struct Poignee(HANDLE);

impl Drop for Poignee {
    fn drop(&mut self) {
        // SAFETY: le handle appartient à la `Poignee`, et ne se ferme qu'ici.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Le tampon d'un SID bien connu : `SECURITY_MAX_SID_SIZE` octets, alignés sur 4 comme un SID.
type TamponDeSid = [u32; 17];

const _: () = assert!(size_of::<TamponDeSid>() == SECURITY_MAX_SID_SIZE as usize);

/// Le SID bien connu `sorte`, fait par `CreateWellKnownSid` ; panique s'il ne se fait pas.
fn sid_connu(sorte: WELL_KNOWN_SID_TYPE) -> TamponDeSid {
    let mut tampon: TamponDeSid = [0; 17];
    let mut taille = SECURITY_MAX_SID_SIZE;
    // SAFETY: le tampon fait `taille` octets, et vit le temps de l'appel.
    unsafe {
        CreateWellKnownSid(
            sorte,
            None,
            Some(PSID(tampon.as_mut_ptr().cast())),
            &raw mut taille,
        )
    }
    .unwrap_or_else(|e| panic!("CreateWellKnownSid({}) : {e}", sorte.0));
    tampon
}

/// Une étiquette d'intégrité et son SID, d'un seul tenant : `SetTokenInformation` en reçoit la
/// taille de l'étiquette plus celle du SID.
#[repr(C)]
struct Etiquette {
    tete: TOKEN_MANDATORY_LABEL,
    sid: TamponDeSid,
}

/// Le niveau d'intégrité que porte `jeton`, lu comme `pilote` le lit (`src/bureau/processus.rs`) :
/// le dernier sous-identifiant du SID de son étiquette ; `None` en toute erreur.
fn niveau_du_jeton(jeton: HANDLE) -> Option<u32> {
    let mut taille_lue = 0u32;
    // SAFETY: le premier appel ne demande que la taille et échoue par construction ; le second
    // reçoit un tampon d'au moins cette taille, avec la taille réelle de ce tampon en octets.
    let _ =
        unsafe { GetTokenInformation(jeton, TokenIntegrityLevel, None, 0, &raw mut taille_lue) };
    let longueur = usize::try_from(taille_lue).ok()?;
    if longueur < size_of::<TOKEN_MANDATORY_LABEL>() {
        return None;
    }
    let mut tampon = vec![0u64; longueur.div_ceil(size_of::<u64>())];
    let octets = u32::try_from(size_of_val(tampon.as_slice())).ok()?;
    unsafe {
        GetTokenInformation(
            jeton,
            TokenIntegrityLevel,
            Some(tampon.as_mut_ptr().cast()),
            octets,
            &raw mut taille_lue,
        )
    }
    .ok()?;
    // SAFETY: le tampon, fait de `u64`, est aligné assez pour l'étiquette que Windows écrit en
    // tête. Le SID qu'elle désigne est dans le même tampon, vivant jusqu'au retour, et se vérifie
    // avant toute lecture ; son sous-identifiant, un `u32`, se lit sans exiger d'alignement.
    let etiquette = unsafe { tampon.as_ptr().cast::<TOKEN_MANDATORY_LABEL>().read() };
    let sid = etiquette.Label.Sid;
    if sid.is_invalid() || !unsafe { IsValidSid(sid) }.as_bool() {
        return None;
    }
    let compte = unsafe { *GetSidSubAuthorityCount(sid) };
    let dernier = compte.checked_sub(1)?;
    Some(unsafe { GetSidSubAuthority(sid, u32::from(dernier)).read_unaligned() })
}

/// Le niveau d'intégrité du jeton de `processus`, nommé `qui` dans la panique ; panique s'il ne se
/// lit pas.
fn niveau_du_jeton_de(processus: HANDLE, qui: &str) -> u32 {
    let mut jeton = HANDLE::default();
    // SAFETY: le jeton ouvert appartient à la `Poignee`, qui le ferme.
    unsafe { OpenProcessToken(processus, TOKEN_QUERY, &raw mut jeton) }
        .unwrap_or_else(|e| panic!("OpenProcessToken ({qui}) : {e}"));
    let jeton = Poignee(jeton);
    niveau_du_jeton(jeton.0)
        .unwrap_or_else(|| panic!("le niveau d'intégrité de {qui} ne se lit pas"))
}

/// Le niveau d'intégrité du processus `pid` (0x2000 moyen, 0x3000 haut) ; panique s'il ne se lit
/// pas.
pub fn niveau_du_processus(pid: u32) -> u32 {
    exiger_la_ci();
    // SAFETY: le handle ouvert appartient à la `Poignee`, qui le ferme.
    let processus = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map(Poignee)
        .unwrap_or_else(|e| panic!("OpenProcess({pid}) : {e}"));
    niveau_du_jeton_de(processus.0, &format!("du processus {pid}"))
}

/// Le niveau d'intégrité des essais eux-mêmes ; panique s'il ne se lit pas.
pub fn niveau_des_essais() -> u32 {
    exiger_la_ci();
    // SAFETY: le pseudo-handle de `GetCurrentProcess` ne se ferme pas.
    niveau_du_jeton_de(unsafe { GetCurrentProcess() }, "des essais")
}

/// Vrai si le groupe `groupe` est actif dans `jeton`, jugé par `CheckTokenMembership` sur un jeton
/// d'emprunt tiré de lui : un groupe en refus seul n'y est pas actif. Panique si l'emprunt ou le
/// jugement échoue.
fn groupe_actif(jeton: &Poignee, groupe: &TamponDeSid) -> bool {
    let mut emprunt = HANDLE::default();
    // SAFETY: le jeton d'emprunt appartient à la `Poignee`, qui le ferme ; le SID et `membre`
    // vivent le temps de l'appel.
    unsafe {
        DuplicateTokenEx(
            jeton.0,
            TOKEN_QUERY,
            None,
            SecurityIdentification,
            TokenImpersonation,
            &raw mut emprunt,
        )
    }
    .unwrap_or_else(|e| panic!("DuplicateTokenEx (le jeton d'emprunt) : {e}"));
    let emprunt = Poignee(emprunt);
    let mut membre = BOOL::default();
    unsafe {
        CheckTokenMembership(
            Some(emprunt.0),
            PSID(groupe.as_ptr().cast_mut().cast()),
            &raw mut membre,
        )
    }
    .unwrap_or_else(|e| panic!("CheckTokenMembership : {e}"));
    membre.as_bool()
}

/// Le jeton `sorte`, tiré de celui des essais et mis au niveau moyen. Vérifié avant de servir : son
/// niveau lu vaut 0x2000 ; le groupe Administrateurs y est inactif pour `Restreint`, actif pour
/// `Abaisse`. Toute étape qui échoue panique, avec son nom.
fn tirer_le_jeton(sorte: Jeton) -> Poignee {
    let mut source = HANDLE::default();
    // SAFETY: le pseudo-handle de `GetCurrentProcess` ne se ferme pas ; chaque jeton ouvert ou fait
    // appartient à une `Poignee`, qui le ferme ; les SID et l'étiquette vivent le temps des appels
    // qui les lisent.
    unsafe { OpenProcessToken(GetCurrentProcess(), DROITS_DU_JETON, &raw mut source) }
        .unwrap_or_else(|e| panic!("OpenProcessToken (le jeton des essais) : {e}"));
    let source = Poignee(source);
    let administrateurs = sid_connu(WinBuiltinAdministratorsSid);
    let mut tire = HANDLE::default();
    match sorte {
        Jeton::Restreint => {
            let refuses = [SID_AND_ATTRIBUTES {
                Sid: PSID(administrateurs.as_ptr().cast_mut().cast()),
                Attributes: 0,
            }];
            unsafe {
                CreateRestrictedToken(
                    source.0,
                    DISABLE_MAX_PRIVILEGE,
                    Some(&refuses),
                    None,
                    None,
                    &raw mut tire,
                )
            }
            .unwrap_or_else(|e| panic!("CreateRestrictedToken : {e}"));
        }
        Jeton::Abaisse => unsafe {
            DuplicateTokenEx(
                source.0,
                DROITS_DU_JETON,
                None,
                SecurityImpersonation,
                TokenPrimary,
                &raw mut tire,
            )
        }
        .unwrap_or_else(|e| panic!("DuplicateTokenEx (le jeton abaissé) : {e}")),
    }
    let tire = Poignee(tire);
    let mut etiquette = Etiquette {
        tete: TOKEN_MANDATORY_LABEL::default(),
        sid: sid_connu(WinMediumLabelSid),
    };
    etiquette.tete.Label = SID_AND_ATTRIBUTES {
        Sid: PSID((&raw mut etiquette.sid).cast()),
        Attributes: SE_GROUP_INTEGRITY,
    };
    let taille = u32::try_from(size_of::<TOKEN_MANDATORY_LABEL>())
        .expect("la taille de l'étiquette")
        + unsafe { GetLengthSid(etiquette.tete.Label.Sid) };
    unsafe {
        SetTokenInformation(
            tire.0,
            TokenIntegrityLevel,
            (&raw const etiquette).cast(),
            taille,
        )
    }
    .unwrap_or_else(|e| panic!("SetTokenInformation(TokenIntegrityLevel) ({sorte:?}) : {e}"));
    let niveau = niveau_du_jeton(tire.0);
    assert!(
        niveau == Some(NIVEAU_MOYEN),
        "le jeton {sorte:?} n'est pas au niveau moyen : {niveau:x?}"
    );
    let actif = groupe_actif(&tire, &administrateurs);
    assert!(
        actif == (sorte == Jeton::Abaisse),
        "le jeton {sorte:?} : groupe Administrateurs actif = {actif}"
    );
    tire
}

/// Ouvre `profil` à un processus du niveau moyen que le groupe Administrateurs ne sert plus : le
/// dossier se marque au niveau moyen (`icacls /setintegritylevel (OI)(CI)M /T /Q`), puis s'ouvre
/// en entier au compte des essais (`icacls /grant <compte>:(OI)(CI)F /T /Q`), comme le profil d'une
/// session ordinaire est à son compte : un dossier né d'un processus élevé peut n'être ouvert
/// qu'aux Administrateurs. Panique si `icacls` ne sort pas en 0.
fn ouvrir_au_niveau_moyen(profil: &Profil) {
    let icacls = dossier_de_la_variable("SystemRoot").join(r"System32\icacls.exe");
    assert!(icacls.is_file(), "{} manque", icacls.display());
    let compte = std::env::var("USERNAME").expect("USERNAME manque");
    let droit = format!("{compte}:(OI)(CI)F");
    for options in [
        ["/setintegritylevel", "(OI)(CI)M", "/T", "/Q"],
        ["/grant", droit.as_str(), "/T", "/Q"],
    ] {
        let mut commande = Command::new(&icacls);
        commande
            .arg(&profil.racine)
            .args(options)
            .envs(profil.variables());
        let s = executer(commande, None);
        assert!(
            s.code == 0,
            "icacls {} : code {} ; {:?} ; {}",
            options[0],
            s.code,
            s.lignes(),
            s.message()
        );
    }
}

/// `texte`, en UTF-16, terminé par un zéro.
fn utf16z(texte: &OsStr) -> Vec<u16> {
    texte.encode_wide().chain([0]).collect()
}

/// La ligne de commande `programme args…`, en UTF-16, terminée par un zéro. Rien n'y est cité :
/// panique si le chemin ou un argument est vide, ou porte une espace, une tabulation ou un
/// guillemet.
fn ligne_de_commande(programme: &Path, args: &[&str]) -> Vec<u16> {
    let programme = programme.to_str().expect("le chemin de pilote, en UTF-8");
    let mots: Vec<&str> = [programme]
        .into_iter()
        .chain(args.iter().copied())
        .collect();
    for mot in &mots {
        assert!(
            !mot.is_empty() && !mot.contains([' ', '\t', '"']),
            "pilote_restreint ne cite aucun argument : {mot:?}"
        );
    }
    utf16z(OsStr::new(&mots.join(" ")))
}

/// Le bloc d'environnement d'un processus lancé dans `profil` : l'environnement des essais, entier,
/// où les variables du profil remplacent les leurs ; trié par nom sans égard à la casse, chaque
/// `nom=valeur` en UTF-16 terminé par un zéro, le bloc par un zéro de plus.
fn bloc_d_environnement(profil: &Profil) -> Vec<u16> {
    let mut variables: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    for (nom, valeur) in profil.variables() {
        variables.retain(|(n, _)| !n.eq_ignore_ascii_case(nom));
        variables.push((OsString::from(nom), valeur));
    }
    variables.sort_by_key(|(nom, _)| nom.to_string_lossy().to_uppercase());
    let mut bloc = Vec::new();
    for (nom, valeur) in &variables {
        bloc.extend(nom.encode_wide());
        bloc.push(u16::from(b'='));
        bloc.extend(valeur.encode_wide());
        bloc.push(0);
    }
    bloc.push(0);
    bloc
}

/// Le fichier `chemin`, créé vide, ou `NUL` ouvert en lecture pour `None`, que l'enfant hérite ;
/// panique s'il ne s'ouvre pas ou ne se rend pas héritable.
fn fichier_herite(chemin: Option<&Path>) -> File {
    let fichier = match chemin {
        Some(chemin) => {
            File::create(chemin).unwrap_or_else(|e| panic!("{} : {e}", chemin.display()))
        }
        None => File::open("NUL").unwrap_or_else(|e| panic!("NUL : {e}")),
    };
    // SAFETY: le handle est celui du fichier, ouvert.
    unsafe {
        SetHandleInformation(
            HANDLE(fichier.as_raw_handle()),
            HANDLE_FLAG_INHERIT.0,
            HANDLE_FLAG_INHERIT,
        )
    }
    .unwrap_or_else(|e| panic!("SetHandleInformation : {e}"));
    fichier
}

/// Lance `pilote` sur `args`, dans `profil`, par `CreateProcessAsUserW` sous un jeton tiré de celui
/// des essais (ADR-0005, « Le niveau d'intégrité se juge par comparaison »), et rend ce qu'il a
/// rendu. Le profil s'ouvre d'abord au niveau moyen et au compte des essais ; les sorties de
/// `pilote` vont dans `restreint-sortie.txt` et `restreint-erreur.txt` du profil, que l'étape de
/// dépôt emporte ; son entrée est `NUL`, son bureau `winsta0\default`, son environnement celui du
/// profil, et il naît sans console. Il a 30 s : au-delà, il est tué, et l'appel panique, avec ses
/// deux sorties et le journal du profil. Il hérite de tout handle héritable des essais, pas des
/// seuls trois fichiers, et ces trois fichiers ne vont à aucun autre enfant parce que la CI lance
/// les essais un à la fois (`--test-threads=1`).
///
/// Avant de lancer, trois preuves, chacune avec sa panique : les essais sont au niveau haut (sinon
/// « le runner n'est pas élevé : l'essai ne prouverait rien ») ; le jeton tiré se lit au niveau
/// moyen ; le groupe Administrateurs y est inactif pour `Jeton::Restreint`, actif pour
/// `Jeton::Abaisse`. Un lancement que Windows refuse panique aussi.
pub fn pilote_restreint(profil: &Profil, args: &[&str], jeton: Jeton) -> Sortie {
    exiger_la_ci();
    let niveau = niveau_des_essais();
    assert!(
        niveau == NIVEAU_HAUT,
        "le runner n'est pas élevé : l'essai ne prouverait rien (niveau {niveau:#x})"
    );
    let tire = tirer_le_jeton(jeton);
    ouvrir_au_niveau_moyen(profil);
    let chemin_sortie = profil.racine.join("restreint-sortie.txt");
    let chemin_erreur = profil.racine.join("restreint-erreur.txt");
    let entree = fichier_herite(None);
    let sortie = fichier_herite(Some(&chemin_sortie));
    let erreur = fichier_herite(Some(&chemin_erreur));
    let exe = Path::new(env!("CARGO_BIN_EXE_pilote"));
    let programme = utf16z(exe.as_os_str());
    let mut ligne = ligne_de_commande(exe, args);
    let environnement = bloc_d_environnement(profil);
    let mut bureau = utf16z(OsStr::new(r"winsta0\default"));
    let demarrage = STARTUPINFOW {
        cb: u32::try_from(size_of::<STARTUPINFOW>()).expect("la taille de STARTUPINFOW"),
        lpDesktop: PWSTR(bureau.as_mut_ptr()),
        dwFlags: STARTF_USESTDHANDLES,
        hStdInput: HANDLE(entree.as_raw_handle()),
        hStdOutput: HANDLE(sortie.as_raw_handle()),
        hStdError: HANDLE(erreur.as_raw_handle()),
        ..Default::default()
    };
    let mut lance = PROCESS_INFORMATION::default();
    let debut = Instant::now();
    // SAFETY: le programme, la ligne, le bureau et le bloc d'environnement, en UTF-16 terminés par
    // un zéro (deux pour le bloc), vivent jusqu'après l'appel, comme les trois fichiers hérités et
    // le jeton ; les deux handles rendus appartiennent chacun à une `Poignee`, qui le ferme.
    unsafe {
        CreateProcessAsUserW(
            Some(tire.0),
            PCWSTR(programme.as_ptr()),
            Some(PWSTR(ligne.as_mut_ptr())),
            None,
            None,
            true,
            CREATE_UNICODE_ENVIRONMENT | DETACHED_PROCESS,
            Some(environnement.as_ptr().cast()),
            PCWSTR::null(),
            &raw const demarrage,
            &raw mut lance,
        )
    }
    .unwrap_or_else(|e| panic!("CreateProcessAsUserW ({jeton:?}) : {e}"));
    let processus = Poignee(lance.hProcess);
    let _fil = Poignee(lance.hThread);
    drop((entree, sortie, erreur));
    // SAFETY: le handle du processus vit jusqu'à la fin de la fonction.
    let attente = unsafe { WaitForSingleObject(processus.0, RESTREINT_MAX_MS) };
    if attente != WAIT_OBJECT_0 {
        let _ = unsafe { TerminateProcess(processus.0, 1) };
        panic!(
            "pilote sous le jeton {jeton:?} n'a pas fini en 30 s ({attente:?}) ; sortie : {:?} ; \
             erreur : {:?} ; journal : {:?}",
            fs::read_to_string(&chemin_sortie),
            fs::read_to_string(&chemin_erreur),
            fs::read_to_string(profil.racine.join(JOURNAL))
        );
    }
    let duree = debut.elapsed();
    let mut code = 0u32;
    unsafe { GetExitCodeProcess(processus.0, &raw mut code) }
        .unwrap_or_else(|e| panic!("GetExitCodeProcess : {e}"));
    Sortie {
        // Les 32 bits tels quels, comme `executer` : un code NTSTATUS (0xC0000142, un lancement
        // sans accès au bureau) reste lisible, négatif.
        code: code.cast_signed(),
        sortie: fs::read(&chemin_sortie)
            .unwrap_or_else(|e| panic!("{} : {e}", chemin_sortie.display())),
        erreur: fs::read(&chemin_erreur)
            .unwrap_or_else(|e| panic!("{} : {e}", chemin_erreur.display())),
        duree,
    }
}

/// Exige que la disposition du clavier de l'application soit la française, par cinq preuves, dans
/// cet ordre, chacune avec sa panique : `pilote activer` sort en 0 ; le premier plan est à
/// l'application ; une fenêtre y est focalisée ; elle est à `msedgewebview2.exe`, dont le fil donne
/// la disposition (ADR-0006, « Les touches et les textes à taper ») ; et cette disposition est
/// 0x040C040C, où `@` et `/` sont à leur place.
///
/// La fenêtre focalisée passe dans la WebView2 un instant après l'activation : la troisième et la
/// quatrième preuve se sondent, 2 s au plus. Chaque pas relit aussi le premier plan, qui doit
/// rester à l'application : `GetGUIThreadInfo(0)` lit le fil au premier plan, et un
/// `msedgewebview2.exe` focalisé ailleurs ne dirait rien de la disposition de l'application. Chaque
/// pas exige enfin un fil lisible pour la fenêtre focalisée : celle-ci peut disparaître entre deux
/// lectures, et `GetKeyboardLayout(0)` lirait alors la disposition du fil de l'essai. La panique de
/// la sonde dit ce qui manquait à son dernier pas, dans l'ordre des preuves.
///
/// `Set-WinUserLanguageList` ne dit pas quand la disposition vaut pour les processus lancés
/// ensuite : les essais du clavier l'exigent avant de juger.
pub fn exiger_la_disposition_francaise(appli: &Appli, profil: &Profil) {
    exiger_la_ci();
    let activer = pilote(profil, &["activer", "--fenetre", &appli.nom], None);
    assert!(
        activer.code == 0,
        "activer a rendu {} : {}",
        activer.code,
        activer.message()
    );
    // SAFETY: `GetForegroundWindow` ne prend rien.
    let premier_plan = pid_de(unsafe { GetForegroundWindow() });
    assert!(
        premier_plan == appli.pid,
        "premier plan sur le PID {premier_plan}, pas sur l'appli {}",
        appli.pid
    );
    let mut lu = Focus::lire();
    let pret = sonder(FOCUS_MAX, || {
        lu = Focus::lire();
        lu.premier_plan == appli.pid && lu.fil != 0 && lu.dans_la_webview2()
    });
    if !pret {
        assert!(
            lu.premier_plan == appli.pid,
            "premier plan sur le PID {}, pas sur l'appli {}",
            lu.premier_plan,
            appli.pid
        );
        assert!(
            !lu.fenetre.is_invalid(),
            "aucune fenêtre focalisée dans l'appli"
        );
        assert!(
            lu.fil != 0,
            "fenêtre focalisée disparue : son fil ne se lit plus"
        );
        panic!(
            "fenêtre focalisée hors de msedgewebview2 : {} {}",
            lu.classe,
            lu.processus.unwrap_or_default()
        );
    }
    // SAFETY: lectures de la disposition d'un fil non nul, puis de cette disposition.
    let hkl = unsafe { GetKeyboardLayout(lu.fil) };
    let arobase = unsafe { VkKeyScanExW(u16::from(b'@'), hkl) };
    let barre = unsafe { VkKeyScanExW(u16::from(b'/'), hkl) };
    let disposition = hkl.0 as usize;
    assert!(
        disposition == HKL_FRANCAIS && arobase == AROBASE_FRANCAIS && barre == BARRE_FRANCAISE,
        "disposition non française sur le runner : HKL 0x{disposition:08X}, '@' 0x{:04X}, '/' 0x{:04X}",
        arobase as u16,
        barre as u16
    );
}

/// Le focus, lu d'un trait : le PID au premier plan, la fenêtre focalisée du fil au premier plan
/// (nulle si elle ne se lit pas), son fil et son processus, lus d'un même appel (0 et `None` si
/// elle n'existe plus), et sa classe.
struct Focus {
    premier_plan: u32,
    fenetre: HWND,
    fil: u32,
    processus: Option<String>,
    classe: String,
}

impl Focus {
    /// Le focus tel qu'il est maintenant.
    fn lire() -> Focus {
        // SAFETY: `GetForegroundWindow` ne prend rien.
        let premier_plan = pid_de(unsafe { GetForegroundWindow() });
        let fenetre = fenetre_focalisee();
        let mut pid = 0u32;
        // SAFETY: `pid` vit le temps de l'appel ; une fenêtre nulle ou détruite rend 0 pour les
        // deux.
        let fil = unsafe { GetWindowThreadProcessId(fenetre, Some(&raw mut pid)) };
        Focus {
            premier_plan,
            fenetre,
            fil,
            processus: if pid == 0 {
                None
            } else {
                nom_du_processus(pid)
            },
            classe: classe(fenetre),
        }
    }

    /// Vrai si la fenêtre focalisée est à `msedgewebview2.exe`.
    fn dans_la_webview2(&self) -> bool {
        self.processus
            .as_deref()
            .is_some_and(|n| n.eq_ignore_ascii_case(WEBVIEW2))
    }
}

/// Les pixels du PNG `chemin`, tel que `pilote capture` l'écrit : sa largeur, sa hauteur, puis ses
/// pixels RGB de 8 bits, ligne après ligne, trois octets par pixel. Panique si le fichier ne
/// s'ouvre pas, ne se décode pas, ou n'est pas en RGB de 8 bits. `png::Decoder` exige un lecteur
/// `BufRead + Seek`, qu'un `File` nu n'est pas.
pub fn image_png(chemin: &Path) -> (u32, u32, Vec<u8>) {
    exiger_la_ci();
    let fichier = File::open(chemin).unwrap_or_else(|e| panic!("{} : {e}", chemin.display()));
    let mut lecteur = png::Decoder::new(BufReader::new(fichier))
        .read_info()
        .unwrap_or_else(|e| panic!("{} : {e}", chemin.display()));
    let taille = lecteur
        .output_buffer_size()
        .unwrap_or_else(|| panic!("{} : image trop grande", chemin.display()));
    let mut pixels = vec![0u8; taille];
    let image = lecteur
        .next_frame(&mut pixels)
        .unwrap_or_else(|e| panic!("{} : {e}", chemin.display()));
    assert!(
        image.color_type == png::ColorType::Rgb && image.bit_depth == png::BitDepth::Eight,
        "{} : {:?} sur {:?}, pas du RGB de 8 bits",
        chemin.display(),
        image.color_type,
        image.bit_depth
    );
    pixels.truncate(image.buffer_size());
    (image.width, image.height, pixels)
}

/// La fenêtre de premier niveau, visible et titrée, du processus de l'application ; panique si ce
/// processus n'en a pas exactement une : un essai qui la lit doit savoir laquelle.
fn fenetre_principale(appli: &Appli) -> HWND {
    let fenetres: Vec<HWND> = fenetres_de_premier_niveau()
        .into_iter()
        .filter(|&h| pid_de(h) == appli.pid && visible(h) && !titre(h).is_empty())
        .collect();
    assert!(
        fenetres.len() == 1,
        "{} (PID {}) a {} fenêtres de premier niveau visibles et titrées, pas une seule",
        appli.nom,
        appli.pid,
        fenetres.len()
    );
    fenetres[0]
}

/// Le rectangle `r` de Windows : son coin haut gauche, puis sa taille ; panique s'il est renversé.
fn rectangle_de(r: RECT) -> (i32, i32, u32, u32) {
    let taille = |debut: i32, fin: i32| {
        u32::try_from(fin - debut).unwrap_or_else(|_| panic!("rectangle renversé : {r:?}"))
    };
    (
        r.left,
        r.top,
        taille(r.left, r.right),
        taille(r.top, r.bottom),
    )
}

/// La fenêtre de premier niveau, visible et titrée, du processus de l'application, en HWND
/// décimal, tel que `--proprietaire` le prend ; panique s'il n'y en a pas exactement une.
pub fn fenetre_de(appli: &Appli) -> isize {
    exiger_la_ci();
    fenetre_principale(appli).0 as isize
}

/// Le propriétaire de la fenêtre de l'application (`GetWindow`, `GW_OWNER`), en HWND décimal, si
/// elle en a un.
pub fn proprietaire_de(appli: &Appli) -> Option<isize> {
    exiger_la_ci();
    // SAFETY: lecture d'une fenêtre ; une erreur ou un nul disent « sans propriétaire ».
    unsafe { GetWindow(fenetre_principale(appli), GW_OWNER) }
        .ok()
        .filter(|p| !p.is_invalid())
        .map(|p| p.0 as isize)
}

/// Le rectangle de la fenêtre de l'application, à l'écran, ombre et bordure invisible comprises
/// (`GetWindowRect`) : le témoin de ce qu'une capture rogne. Panique s'il ne se lit pas.
pub fn rectangle(appli: &Appli) -> (i32, i32, u32, u32) {
    exiger_la_ci();
    let mut lu = RECT::default();
    // SAFETY: `lu` vit le temps de l'appel.
    unsafe { GetWindowRect(fenetre_principale(appli), &raw mut lu) }
        .unwrap_or_else(|e| panic!("GetWindowRect : {e}"));
    rectangle_de(lu)
}

/// La zone cliente de la fenêtre de l'application, à l'écran : son coin haut gauche
/// (`ClientToScreen`), puis sa taille (`GetClientRect`). Panique si elle ne se lit pas.
pub fn zone_cliente(appli: &Appli) -> (i32, i32, u32, u32) {
    exiger_la_ci();
    let fenetre = fenetre_principale(appli);
    let mut zone = RECT::default();
    // SAFETY: `zone` vit le temps de l'appel.
    unsafe { GetClientRect(fenetre, &raw mut zone) }
        .unwrap_or_else(|e| panic!("GetClientRect : {e}"));
    let mut coin = POINT {
        x: zone.left,
        y: zone.top,
    };
    // SAFETY: `coin` vit le temps de l'appel.
    let porte = unsafe { ClientToScreen(fenetre, &raw mut coin) };
    assert!(porte.as_bool(), "ClientToScreen a échoué");
    let (_, _, largeur, hauteur) = rectangle_de(zone);
    (coin.x, coin.y, largeur, hauteur)
}

/// Le cadre de DWM de la fenêtre de l'application, à l'écran (`DWMWA_EXTENDED_FRAME_BOUNDS`) : le
/// rectangle visible, sans l'ombre. Panique s'il ne se lit pas.
pub fn cadre_dwm(appli: &Appli) -> (i32, i32, u32, u32) {
    exiger_la_ci();
    let mut cadre = RECT::default();
    // SAFETY: `cadre` est un `RECT`, dont la taille est passée.
    unsafe {
        DwmGetWindowAttribute(
            fenetre_principale(appli),
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut cadre).cast(),
            u32::try_from(size_of::<RECT>()).expect("la taille de RECT"),
        )
    }
    .unwrap_or_else(|e| panic!("DwmGetWindowAttribute : {e}"));
    rectangle_de(cadre)
}

/// La position du pointeur, à l'écran (`GetCursorPos`) ; panique si elle ne se lit pas.
pub fn position_du_pointeur() -> (i32, i32) {
    exiger_la_ci();
    let mut point = POINT::default();
    // SAFETY: `point` vit le temps de l'appel.
    unsafe { GetCursorPos(&raw mut point) }.unwrap_or_else(|e| panic!("GetCursorPos : {e}"));
    (point.x, point.y)
}

/// Le DPI de la fenêtre de l'application (`GetDpiForWindow`) : celui de son écran, puisque
/// l'application est sensible au DPI de chaque écran, quoi que soit le processus des essais.
pub fn dpi(appli: &Appli) -> u32 {
    exiger_la_ci();
    // SAFETY: lecture d'une fenêtre ; une fenêtre détruite depuis rend 0.
    unsafe { GetDpiForWindow(fenetre_principale(appli)) }
}

/// Panique si la fenêtre de l'application n'est pas à 96 DPI : le processus des essais n'est pas
/// sensible au DPI, et ses pixels n'égalent ceux de `pilote` qu'à 96 DPI. Chaque essai qui compare
/// des pixels de `pilote` à ceux des essais, ou vise un point de la page, commence par elle.
pub fn exiger_96_dpi(appli: &Appli) {
    exiger_la_ci();
    let lu = dpi(appli);
    assert!(
        lu == 96,
        "le runner n'est pas à 96 DPI : l'essai ne prouverait rien ({lu} DPI)"
    );
}

/// Le PID de la fenêtre de premier niveau sous le point d'écran (`WindowFromPoint`, qui rend la
/// fenêtre fille, puis `GetAncestor`, `GA_ROOT`) ; `None` s'il n'y a aucune fenêtre sous le point,
/// ou que son processus ne se lit pas.
pub fn fenetre_au_point(x: i32, y: i32) -> Option<u32> {
    exiger_la_ci();
    // SAFETY: lectures de fenêtres ; une fenêtre nulle rend une racine nulle.
    let racine = unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) };
    Some(pid_de(racine)).filter(|&pid| pid != 0)
}

/// Le bureau virtuel, tous les écrans compris (`GetSystemMetrics`) : son coin haut gauche, qui peut
/// être négatif, puis sa taille.
pub fn bureau_virtuel() -> (i32, i32, u32, u32) {
    exiger_la_ci();
    // SAFETY: lectures de mesures du système, qui ne prennent qu'un indice.
    let (x, y, largeur, hauteur) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    (
        x,
        y,
        u32::try_from(largeur).expect("la largeur du bureau virtuel"),
        u32::try_from(hauteur).expect("la hauteur du bureau virtuel"),
    )
}

/// Les HWND (`CurrentNativeWindowHandle`, en décimal, 0 pour un élément sans fenêtre) des enfants
/// directs de la fenêtre de l'application dans la vue de contrôle de l'automatisation, celle que
/// lit `pilote` (`ElementFromHandle`, puis `ControlViewWalker`, `GetFirstChildElement` et
/// `GetNextSiblingElement`), lus sur un fil neuf initialisé en MTA, comme `pilote` lit l'arbre
/// (ADR-0005, « Ce que la tranche 2 précise ou change », COM en MTA). Panique si l'automatisation
/// ne s'ouvre pas ou qu'une lecture échoue : la panique du fil est rendue telle quelle.
pub fn enfants_uia(appli: &Appli) -> Vec<isize> {
    exiger_la_ci();
    let fenetre = fenetre_de(appli);
    let fil = thread::Builder::new()
        .name("enfants-uia".into())
        .spawn(move || {
            // SAFETY: aucun argument réservé ; un appel sur ce fil neuf, équilibré plus bas par
            // `CoUninitialize` s'il a réussi.
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            assert!(com.is_ok(), "CoInitializeEx : {com:?}");
            let lus = lire_les_enfants_uia(fenetre);
            // SAFETY: équilibre l'initialisation réussie de ce fil, après la dernière lecture,
            // dont chaque interface est déjà relâchée.
            unsafe { CoUninitialize() };
            lus
        })
        .expect("le fil de l'automatisation");
    fil.join()
        .unwrap_or_else(|panique| std::panic::resume_unwind(panique))
}

/// Les enfants directs de la fenêtre `fenetre` dans la vue de contrôle, chacun par son HWND, sur le
/// fil courant, où COM est initialisé. Le dernier frère passé, l'automatisation rend un pointeur
/// nul, que la crate `windows` donne en erreur de code 0 : c'est la fin, toute autre erreur panique.
fn lire_les_enfants_uia(fenetre: isize) -> Vec<isize> {
    let suivant = |lu: windows::core::Result<IUIAutomationElement>, appel: &str| match lu {
        Ok(element) => Some(element),
        Err(e) if e.code().0 == 0 => None,
        Err(e) => panic!("{appel} : {e}"),
    };
    // SAFETY: COM est initialisé sur ce fil ; le CLSID est une constante de la crate ; chaque
    // interface obtenue est tenue par la crate, appelée sur ce fil, et relâchée à sa sortie de
    // portée, avant le retour.
    unsafe {
        let client: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
            .unwrap_or_else(|e| panic!("l'automatisation ne s'ouvre pas : {e}"));
        let racine = client
            .ElementFromHandle(HWND(fenetre as *mut core::ffi::c_void))
            .unwrap_or_else(|e| panic!("ElementFromHandle : {e}"));
        let marcheur = client
            .ControlViewWalker()
            .unwrap_or_else(|e| panic!("ControlViewWalker : {e}"));
        let mut lus = Vec::new();
        let mut enfant = suivant(
            marcheur.GetFirstChildElement(&racine),
            "GetFirstChildElement",
        );
        while let Some(element) = enfant {
            let h = element
                .CurrentNativeWindowHandle()
                .unwrap_or_else(|e| panic!("CurrentNativeWindowHandle : {e}"));
            lus.push(h.0 as isize);
            enfant = suivant(
                marcheur.GetNextSiblingElement(&element),
                "GetNextSiblingElement",
            );
        }
        lus
    }
}

/// Vrai si une fenêtre de premier niveau du processus `pid`, visible et titrée, est réduite.
pub fn est_reduite(pid: u32) -> bool {
    exiger_la_ci();
    fenetres_de_premier_niveau().into_iter().any(|h| {
        // SAFETY: lecture d'une fenêtre ; une fenêtre détruite depuis rend faux.
        pid_de(h) == pid && visible(h) && !titre(h).is_empty() && unsafe { IsIconic(h) }.as_bool()
    })
}

/// Le cadre des Paramètres, réduit, et son titre lu avant la réduction. `Drop` les ferme
/// (`WM_CLOSE`, posté sans attendre de réponse) : les Paramètres ne restent pas ouverts pour les
/// essais suivants, même quand l'essai échoue.
pub struct Parametres {
    pub titre: String,
    cadre: HWND,
}

/// Les règles de la liste de refus qui refusent le cadre des Paramètres, telles que
/// `Parametres::regle` les nomme : un enfant `SystemSettings.exe` ; sinon l'AUMID des Paramètres ;
/// sinon ni AUMID ni enfant lisible d'un autre processus.
pub const REGLES_QUI_REFUSENT: [&str; 3] = [REGLE_ENFANT, REGLE_AUMID, REGLE_RIEN_DE_LISIBLE];

/// Le cadre porte une fenêtre enfant de `SystemSettings.exe`.
pub const REGLE_ENFANT: &str = "enfant SystemSettings";

/// L'AUMID du cadre est celui des Paramètres.
const REGLE_AUMID: &str = "AUMID des Paramètres";

/// Le cadre n'a pas d'AUMID lisible, et aucun enfant d'un autre processus ne s'y lit.
const REGLE_RIEN_DE_LISIBLE: &str = "ni enfant ni AUMID lisibles";

/// L'AUMID du cadre se lit, et c'est celui d'une autre application : aucune règle ne refuse.
const REGLE_AUTRE_AUMID: &str = "AUMID d'une autre application";

/// Le cadre n'a pas d'AUMID lisible, mais un enfant d'un autre processus que `SystemSettings.exe`
/// s'y lit : aucune règle ne refuse.
const REGLE_AUTRE_ENFANT: &str = "enfant d'un autre processus, sans AUMID";

impl Parametres {
    /// Vrai si le cadre est réduit (`IsIconic`), lu maintenant.
    pub fn est_reduit(&self) -> bool {
        exiger_la_ci();
        // SAFETY: lecture d'une fenêtre ; une fenêtre détruite depuis rend faux.
        unsafe { IsIconic(self.cadre) }.as_bool()
    }

    /// La règle de la liste de refus que désigne, pour le cadre, la lecture que l'essai en fait
    /// maintenant, dans l'ordre où `pilote` les juge (`refus::fenetre_refusee`) : « enfant
    /// SystemSettings », « AUMID des Paramètres » ou « ni enfant ni AUMID lisibles », les trois de
    /// `REGLES_QUI_REFUSENT` ; sinon « AUMID d'une autre application » ou « enfant d'un autre
    /// processus, sans AUMID », qui ne refusent pas.
    ///
    /// Les enfants sont ceux qu'un autre processus que celui du cadre porte, et qui se lisent dans
    /// l'instantané des processus ; l'AUMID se lit sur un fil neuf en STA, comme `pilote` le lit
    /// (ADR-0005, « Ce que la tranche 2 précise ou change », COM en MTA). Ce n'est pas tout
    /// `fenetre_refusee` : seul l'enfant `SystemSettings.exe` y compte, quand `pilote` refuse aussi
    /// l'enfant de tout autre processus de sa liste, sous un autre message ; et ni le processus du
    /// cadre ni sa classe, lue quand le cadre a été trouvé, ne s'y rejugent.
    pub fn regle(&self) -> &'static str {
        exiger_la_ci();
        let tous = instantane();
        let du_cadre = pid_de(self.cadre);
        let autres: Vec<&Processus> = enfants(self.cadre)
            .into_iter()
            .map(pid_de)
            .filter(|&pid| pid != 0 && pid != du_cadre)
            .filter_map(|pid| tous.iter().find(|p| p.pid == pid))
            .collect();
        if autres
            .iter()
            .any(|p| p.nom.eq_ignore_ascii_case(PARAMETRES))
        {
            return REGLE_ENFANT;
        }
        match aumid_en_sta(self.cadre) {
            Some(aumid) if aumid.eq_ignore_ascii_case(AUMID_PARAMETRES) => REGLE_AUMID,
            Some(_) => REGLE_AUTRE_AUMID,
            None if autres.is_empty() => REGLE_RIEN_DE_LISIBLE,
            None => REGLE_AUTRE_ENFANT,
        }
    }
}

/// L'AUMID de la fenêtre `h`, lu sur un fil neuf initialisé en STA, comme `pilote` lit ceux d'une
/// énumération (`src/bureau/fenetres.rs`, `aumids`) ; `None` s'il est vide ou ne se lit pas. Le fil
/// reçoit l'identifiant de la fenêtre, un entier, puisqu'un `HWND` n'est pas `Send`. Panique si le
/// fil ne naît pas ou n'entre pas en STA : la lecture ne dirait pas ce que lit `pilote`.
fn aumid_en_sta(h: HWND) -> Option<String> {
    let fenetre = h.0 as isize;
    let fil = thread::Builder::new()
        .name("aumid".into())
        .spawn(move || {
            // SAFETY: aucun argument réservé ; un appel sur ce fil neuf, équilibré plus bas par
            // `CoUninitialize` s'il a réussi.
            let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            assert!(com.is_ok(), "CoInitializeEx : {com:?}");
            let lu = aumid(HWND(fenetre as *mut core::ffi::c_void));
            // SAFETY: équilibre l'initialisation réussie de ce fil, après la lecture, dont chaque
            // interface est déjà relâchée.
            unsafe { CoUninitialize() };
            lu
        })
        .expect("le fil de l'AUMID");
    fil.join()
        .unwrap_or_else(|panique| std::panic::resume_unwind(panique))
}

impl Drop for Parametres {
    fn drop(&mut self) {
        // SAFETY: un message posté à une fenêtre détruite depuis échoue, sans suite.
        let _ = unsafe { PostMessageW(Some(self.cadre), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

/// Trouve le cadre des Paramètres, une fenêtre de premier niveau visible et titrée de classe
/// `ApplicationFrameWindow`, par son AUMID ou par son enfant `SystemSettings.exe`, qui se détache
/// une fois le cadre réduit ; lit son titre, puis le réduit (`ShowWindow`, `SW_MINIMIZE`). Le
/// retour de `ShowWindow` ne dit pas la réduction, et des Paramètres qui finissent leur lancement
/// peuvent se restaurer : `IsIconic` se sonde, 5 s au plus, et chaque pas où le cadre n'est pas
/// réduit redemande la réduction. Rend le cadre réduit et son titre ; `None` s'il ne le trouve pas.
/// Panique si le cadre ne se réduit pas en 5 s ; sa garde, née dès qu'il est trouvé, le ferme
/// alors aussi.
pub fn reduire_les_parametres() -> Option<Parametres> {
    exiger_la_ci();
    // L'AUMID se lit par une interface COM, qui demande COM sur ce fil ; S_FALSE et
    // RPC_E_CHANGED_MODE disent COM déjà là, et un échec laisse l'AUMID illisible.
    // SAFETY: aucun argument réservé.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let cadre = fenetres_de_premier_niveau().into_iter().find(|&h| {
        visible(h)
            && classe(h).eq_ignore_ascii_case(CLASSE_CADRE)
            && !titre(h).is_empty()
            && (aumid(h).is_some_and(|a| a.eq_ignore_ascii_case(AUMID_PARAMETRES))
                || enfants(h).into_iter().any(|e| {
                    nom_du_processus(pid_de(e)).is_some_and(|n| n.eq_ignore_ascii_case(PARAMETRES))
                }))
    })?;
    let parametres = Parametres {
        titre: titre(cadre),
        cadre,
    };
    // SAFETY: une fenêtre détruite depuis rend faux, sans suite ; `IsIconic` la lit de même.
    let _ = unsafe { ShowWindow(cadre, SW_MINIMIZE) };
    let reduit = sonder(DELAI, || {
        let reduit = unsafe { IsIconic(cadre) }.as_bool();
        if !reduit {
            let _ = unsafe { ShowWindow(cadre, SW_MINIMIZE) };
        }
        reduit
    });
    assert!(
        reduit,
        "le cadre des Paramètres « {} » ne se réduit pas en 5 s",
        parametres.titre
    );
    Some(parametres)
}

/// Vrai si une fenêtre de premier niveau visible et sans titre est à un processus `processus`,
/// nommé sans `.exe`, de l'arbre de `racine` : une liste déroulante ouverte dans la WebView2 de
/// l'application en est une. L'arbre borne la recherche : un `msedgewebview2.exe` d'une autre
/// application ne compte pas. Il est celui du domaine, qui écarte un PID repris par l'heure de
/// création.
pub fn fenetre_sans_titre_de(processus: &str, racine: u32) -> bool {
    exiger_la_ci();
    let exe = format!("{processus}.exe");
    let arbre = arbre(&[racine], &instantane());
    fenetres_de_premier_niveau().into_iter().any(|h| {
        let pid = pid_de(h);
        visible(h)
            && titre(h).is_empty()
            && arbre.contains(&pid)
            && nom_du_processus(pid).is_some_and(|n| n.eq_ignore_ascii_case(&exe))
    })
}

/// Les processus du poste, chacun avec son parent, le nom de son exécutable et son heure de
/// création (`CreateToolhelp32Snapshot`). La fin du parcours arrive en `ERROR_NO_MORE_FILES` ;
/// toute autre erreur panique, car un instantané tronqué cacherait un processus de l'arbre.
fn instantane() -> Vec<Processus> {
    // SAFETY: l'instantané se ferme sur tous les chemins ; `entree` porte sa taille dans `dwSize`,
    // comme `Process32FirstW` l'exige.
    let liste = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
        .unwrap_or_else(|e| panic!("CreateToolhelp32Snapshot : {e}"));
    let mut entree = PROCESSENTRY32W {
        dwSize: u32::try_from(size_of::<PROCESSENTRY32W>()).expect("la taille de PROCESSENTRY32W"),
        ..Default::default()
    };
    let mut lus = Vec::new();
    let mut suite = unsafe { Process32FirstW(liste, &raw mut entree) };
    let fin = loop {
        if let Err(e) = suite {
            break e;
        }
        let nom = &entree.szExeFile;
        let longueur = nom.iter().position(|&c| c == 0).unwrap_or(nom.len());
        lus.push(Processus {
            pid: entree.th32ProcessID,
            parent: entree.th32ParentProcessID,
            nom: String::from_utf16_lossy(&nom[..longueur]),
            creation: creation(entree.th32ProcessID),
        });
        suite = unsafe { Process32NextW(liste, &raw mut entree) };
    };
    let _ = unsafe { CloseHandle(liste) };
    assert!(
        fin.code() == ERROR_NO_MORE_FILES.to_hresult(),
        "instantané des processus tronqué : {fin}"
    );
    lus
}

/// L'heure de création du processus `pid`, en intervalles de 100 ns depuis 1601 ; `None` s'il ne
/// s'ouvre pas ou que l'heure ne se lit pas.
fn creation(pid: u32) -> Option<u64> {
    // SAFETY: le handle ouvert se ferme sur tous les chemins ; les quatre `FILETIME` vivent le
    // temps de l'appel.
    let processus = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut temps = [FILETIME::default(); 4];
    let [naissance, sortie, noyau, utilisateur] = &mut temps;
    let lu = unsafe { GetProcessTimes(processus, naissance, sortie, noyau, utilisateur) };
    let _ = unsafe { CloseHandle(processus) };
    lu.ok()?;
    Some((u64::from(naissance.dwHighDateTime) << 32) | u64::from(naissance.dwLowDateTime))
}

/// Verr. Maj allumée le temps d'un essai : `Drop` l'éteint. Les essais suivants qui tapent comme au
/// clavier refuseraient tous sur « Verr. Maj est allumée », loin de la cause.
pub struct VerrMaj;

impl VerrMaj {
    /// Allume Verr. Maj, si elle ne l'est pas, et attend qu'elle le soit, 2 s au plus ; panique si
    /// la frappe n'insère pas ses deux événements ou si la touche ne s'allume pas. La garde naît
    /// avant la frappe : quand l'une de ces paniques arrive, son `Drop` éteint quand même la
    /// touche.
    pub fn allumer() -> VerrMaj {
        exiger_la_ci();
        let garde = VerrMaj;
        if !verr_maj_allumee() {
            let inseres = basculer_verr_maj();
            assert_eq!(
                inseres, 2,
                "SendInput n'a inséré que {inseres} événements sur 2 pour allumer Verr. Maj"
            );
        }
        assert!(
            sonder(VERR_MAJ_MAX, verr_maj_allumee),
            "Verr. Maj ne s'allume pas"
        );
        garde
    }
}

impl Drop for VerrMaj {
    /// Éteint Verr. Maj si elle est allumée, puis attend qu'elle soit éteinte, 2 s au plus. Rien n'y
    /// panique : une panique pendant le déroulement d'un essai déjà en échec avorterait tout le
    /// binaire des essais. Une frappe incomplète, une touche encore allumée ou illisible s'écrivent
    /// sur la sortie d'erreur.
    fn drop(&mut self) {
        match lire_verr_maj() {
            Some(false) => return,
            Some(true) => {}
            None => {
                eprintln!(
                    "Verr. Maj ne se lit pas : elle reste peut-être allumée, et les essais \
                     suivants qui tapent comme au clavier refuseraient"
                );
                return;
            }
        }
        let inseres = basculer_verr_maj();
        if inseres != 2 {
            eprintln!(
                "SendInput n'a inséré que {inseres} événements sur 2 pour éteindre Verr. Maj"
            );
        }
        if !sonder_sans_exiger(VERR_MAJ_MAX, || lire_verr_maj() == Some(false)) {
            eprintln!(
                "Verr. Maj n'est pas éteinte 2 s après sa frappe : les essais suivants qui tapent \
                 comme au clavier refuseront sur « Verr. Maj est allumée »"
            );
        }
    }
}

/// Vrai si Verr. Maj est allumée ; panique si elle ne se lit pas.
fn verr_maj_allumee() -> bool {
    lire_verr_maj().expect("la lecture de Verr. Maj")
}

/// Verr. Maj, lue par `GetKeyState` sur un fil neuf : la file d'entrée d'un fil naît avec l'état du
/// clavier de ce moment, et celle d'un fil déjà vivant ne le suit qu'en lisant ses messages, ce que
/// les essais ne font pas. `None` si ce fil ne naît pas ou ne répond pas : la lecture ne panique
/// jamais.
fn lire_verr_maj() -> Option<bool> {
    thread::Builder::new()
        // SAFETY: lecture de l'état d'une touche.
        .spawn(|| unsafe { GetKeyState(i32::from(VK_CAPITAL.0)) } & 1 != 0)
        .ok()?
        .join()
        .ok()
}

/// Frappe Verr. Maj, enfoncée puis relâchée, d'un seul envoi, et rend le nombre d'événements que
/// `SendInput` a insérés, 2 quand la frappe est entière.
fn basculer_verr_maj() -> u32 {
    let touche = |drapeaux: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_CAPITAL,
                wScan: 0x3A,
                dwFlags: drapeaux,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let lot = [touche(KEYBD_EVENT_FLAGS(0)), touche(KEYEVENTF_KEYUP)];
    // SAFETY: chaque `INPUT` porte la variante du clavier que dit son type ; la taille passée est
    // celle d'un `INPUT`.
    unsafe { SendInput(&lot, TAILLE_INPUT) }
}

/// Les boutons de la souris échangés (`SwapMouseButton(TRUE)`) le temps de la garde : le réglage
/// vaut pour toute la session de Windows, `pilote` compris. `Drop` les remet à leur place, sans
/// paniquer, essai en échec compris : un runner laissé aux boutons inversés ferait cliquer à droite
/// tout ce qui suit.
pub struct BoutonsInverses;

impl BoutonsInverses {
    /// Échange les boutons de la souris. La garde naît avant l'appel : son `Drop` les remet même
    /// si l'essai panique juste après. Le retour de `SwapMouseButton` dit l'état d'avant, pas la
    /// réussite : qui pose la garde vérifie ensuite `boutons_sont_inverses`.
    pub fn poser() -> BoutonsInverses {
        exiger_la_ci();
        let garde = BoutonsInverses;
        // SAFETY: l'appel ne prend qu'un booléen, et rend l'état d'avant.
        let _ = unsafe { SwapMouseButton(true) };
        garde
    }
}

impl Drop for BoutonsInverses {
    /// Remet les boutons à leur place. Rien n'y panique : une panique pendant le déroulement d'un
    /// essai déjà en échec avorterait tout le binaire des essais.
    fn drop(&mut self) {
        // SAFETY: l'appel ne prend qu'un booléen, et rend l'état d'avant.
        let _ = unsafe { SwapMouseButton(false) };
    }
}

/// Vrai si le réglage de la souris inverse ses boutons (`GetSystemMetrics`, `SM_SWAPBUTTON`), lu
/// maintenant, comme `pilote` le lit : le témoin de `BoutonsInverses`.
pub fn boutons_sont_inverses() -> bool {
    exiger_la_ci();
    // SAFETY: lecture d'une mesure du système, qui ne prend qu'un indice.
    unsafe { GetSystemMetrics(SM_SWAPBUTTON) != 0 }
}

/// La taille d'un `INPUT`, passée à `SendInput`. La compilation vérifie qu'elle tient dans un
/// `i32` : la frappe de Verr. Maj, que `Drop` appelle, n'a ainsi aucune conversion qui panique.
const TAILLE_INPUT: i32 = {
    assert!(size_of::<INPUT>() <= i32::MAX as usize);
    size_of::<INPUT>() as i32
};

/// La fenêtre focalisée du fil au premier plan (`GetGUIThreadInfo`) ; nulle si elle ne se lit pas.
fn fenetre_focalisee() -> HWND {
    let mut info = GUITHREADINFO {
        cbSize: u32::try_from(size_of::<GUITHREADINFO>()).expect("la taille de GUITHREADINFO"),
        ..Default::default()
    };
    // SAFETY: `info` porte sa taille dans `cbSize` ; en erreur, ses fenêtres restent nulles.
    match unsafe { GetGUIThreadInfo(0, &raw mut info) } {
        Ok(()) => info.hwndFocus,
        Err(_) => HWND::default(),
    }
}

/// Les fenêtres de premier niveau, dans l'ordre d'`EnumWindows`.
fn fenetres_de_premier_niveau() -> Vec<HWND> {
    let mut liste: Vec<HWND> = Vec::new();
    // SAFETY: `collecter` ne reçoit que le pointeur vers `liste`, qui vit jusqu'au retour
    // d'`EnumWindows`, lequel n'appelle le rappel que pendant l'appel.
    unsafe { EnumWindows(Some(collecter), LPARAM(&raw mut liste as isize)) }
        .unwrap_or_else(|e| panic!("EnumWindows : {e}"));
    liste
}

/// Les fenêtres enfants de `h`, à toute profondeur ; l'énumération part de `h`, jamais du bureau.
fn enfants(h: HWND) -> Vec<HWND> {
    let mut liste: Vec<HWND> = Vec::new();
    // SAFETY: comme pour `fenetres_de_premier_niveau` ; le retour ne porte rien.
    let _ = unsafe { EnumChildWindows(Some(h), Some(collecter), LPARAM(&raw mut liste as isize)) };
    liste
}

/// Le rappel d'`EnumWindows` et d'`EnumChildWindows` : ajoute la fenêtre à la liste que porte
/// `liste`, et rend toujours vrai, pour que l'énumération aille à son terme.
unsafe extern "system" fn collecter(h: HWND, liste: LPARAM) -> BOOL {
    // SAFETY: `liste` porte le pointeur vers un `Vec<HWND>` que l'appelant tient en vie et
    // n'emprunte pas pendant l'énumération.
    let liste = unsafe { &mut *(liste.0 as *mut Vec<HWND>) };
    liste.push(h);
    BOOL::from(true)
}

/// Le processus de la fenêtre `h` ; 0 si elle n'existe plus.
fn pid_de(h: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: `pid` vit le temps de l'appel.
    unsafe { GetWindowThreadProcessId(h, Some(&raw mut pid)) };
    pid
}

/// Vrai si la fenêtre `h` est visible.
fn visible(h: HWND) -> bool {
    // SAFETY: lecture d'une fenêtre ; une fenêtre détruite rend faux.
    unsafe { IsWindowVisible(h) }.as_bool()
}

/// Le titre de la fenêtre `h`, vide si elle n'en a pas.
fn titre(h: HWND) -> String {
    // SAFETY: lectures d'une fenêtre ; `tampon` porte sa longueur, que `GetWindowTextW` respecte.
    let longueur = unsafe { GetWindowTextLengthW(h) };
    let mut tampon = vec![0u16; usize::try_from(longueur).unwrap_or(0) + 1];
    let lus = unsafe { GetWindowTextW(h, &mut tampon) };
    let lus = usize::try_from(lus).unwrap_or(0).min(tampon.len());
    String::from_utf16_lossy(&tampon[..lus])
}

/// La classe de la fenêtre `h`, vide si elle ne se lit pas.
fn classe(h: HWND) -> String {
    let mut tampon = [0u16; 257];
    // SAFETY: `tampon` porte sa longueur, que `GetClassNameW` respecte.
    let lus = unsafe { GetClassNameW(h, &mut tampon) };
    let lus = usize::try_from(lus).unwrap_or(0).min(tampon.len());
    String::from_utf16_lossy(&tampon[..lus])
}

/// Le nom de l'exécutable du processus `pid`, `.exe` compris ; `None` s'il ne se lit pas.
fn nom_du_processus(pid: u32) -> Option<String> {
    // SAFETY: le handle ouvert se ferme sur tous les chemins ; `tampon` porte sa longueur dans
    // `longueur`, que `QueryFullProcessImageNameW` respecte et réécrit.
    let processus = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut tampon = [0u16; 1024];
    let mut longueur = u32::try_from(tampon.len()).unwrap_or(0);
    let lu = unsafe {
        QueryFullProcessImageNameW(
            processus,
            PROCESS_NAME_WIN32,
            PWSTR(tampon.as_mut_ptr()),
            &raw mut longueur,
        )
    };
    let _ = unsafe { CloseHandle(processus) };
    lu.ok()?;
    let longueur = usize::try_from(longueur).unwrap_or(0).min(tampon.len());
    let chemin = PathBuf::from(String::from_utf16_lossy(&tampon[..longueur]));
    chemin
        .file_name()
        .map(|nom| nom.to_string_lossy().into_owned())
}

/// L'AUMID de la fenêtre `h` (`PKEY_AppUserModel_ID`) ; `None` s'il est vide ou ne se lit pas.
fn aumid(h: HWND) -> Option<String> {
    // SAFETY: le magasin se lit puis se relâche à sa sortie de portée ; la valeur lue est vidée
    // par `PropVariantClear`, et le texte alloué libéré par `CoTaskMemFree`, sur tous les chemins.
    let magasin: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(h) }.ok()?;
    let mut valeur = unsafe { magasin.GetValue(&PKEY_AppUserModel_ID) }.ok()?;
    let texte = unsafe { PropVariantToStringAlloc(&raw const valeur) };
    let _ = unsafe { PropVariantClear(&raw mut valeur) };
    let texte = texte.ok()?;
    let lu = (!texte.is_null()).then(|| String::from_utf16_lossy(unsafe { texte.as_wide() }));
    unsafe { CoTaskMemFree(Some(texte.0.cast_const().cast())) };
    lu.filter(|aumid| !aumid.is_empty())
}
