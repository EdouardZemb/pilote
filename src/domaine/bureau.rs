//! Le bureau abstrait : tout ce que le domaine lit du poste, et tout ce qu'il y fait, passe par le
//! trait `Bureau` (ADR-0003). La couche Windows le réalise sans rien décider ; le faux bureau des
//! tests le joue sans fenêtre. Le temps y est `Moment` et `Duree`, des millisecondes : le domaine
//! ne lit jamais l'horloge lui-même, et n'attend que par `attendre`.

use crate::domaine::fenetre::FenetreLue;
use crate::domaine::fenetre::IdFenetre;
use crate::domaine::fenetre::PremierPlan;
use crate::domaine::journal::DateLocale;
use crate::domaine::processus::Processus;
use crate::domaine::texte::Disposition;
use std::path::Path;

pub use crate::domaine::element::ElementLu;
pub use crate::domaine::element::ErreurUia;
pub use crate::domaine::texte::Produit;
pub use crate::domaine::touches::Evenement;

/// Un instant d'une horloge monotone, en millisecondes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment(pub u64);

/// Une durée, en millisecondes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Duree(pub u64);

/// L'issue de la prise du verrou des gestes (`Local\pilote-gestes`) : pris ; repris d'un détenteur
/// mort sans le rendre (`WAIT_ABANDONED`, qui en donne la propriété) ; ou occupé au-delà du délai.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EtatVerrou {
    Pris,
    Repris,
    Occupe,
}

/// Les trois faits lus qui disent si le poste est verrouillé (ADR-0005, « Le poste verrouillé ») :
/// le nom du bureau d'entrée (`OpenInputDesktop`), puis les drapeaux et l'état de la session
/// (`WTSQuerySessionInformationW`, `WTSSessionInfoEx`). `None` : le fait ne se lit pas.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct EtatSession {
    pub bureau_d_entree: Option<String>,
    pub drapeaux: Option<i32>,
    pub etat: Option<i32>,
}

/// Une lecture ou une action du système qui a échoué, et ce qui a échoué, en clair.
#[derive(Clone, Debug, PartialEq)]
pub struct ErreurSysteme(pub String);

/// Les drapeaux de la session : verrouillée (`WTS_SESSIONSTATE_LOCK`).
pub const WTS_VERROUILLE: i32 = 0;
/// Les drapeaux de la session : déverrouillée (`WTS_SESSIONSTATE_UNLOCK`).
pub const WTS_DEVERROUILLE: i32 = 1;
/// Les drapeaux de la session : inconnus (`WTS_SESSIONSTATE_UNKNOWN`, 0xFFFFFFFF).
pub const WTS_INCONNU: i32 = -1;
/// L'état de la session : active (`WTSActive`).
pub const WTS_ACTIF: i32 = 0;

/// Un rectangle à l'écran, en pixels physiques : son coin haut gauche, puis sa taille.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub largeur: u32,
    pub hauteur: u32,
}

/// Un point de l'écran, en pixels physiques.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// Les délais de l'automatisation : celui de la connexion à un fournisseur, et celui de chaque
/// transaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DelaisUia {
    pub connexion: Duree,
    pub transaction: Duree,
}

/// Le focus du système : son processus, son marquage, et son indice dans la dernière lecture de
/// l'arbre (`None` s'il n'en est pas un élément).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FocusLu {
    pub pid: u32,
    pub motdepasse: bool,
    pub indice: Option<usize>,
}

/// L'état courant d'un élément, relu : `coche`, l'état du motif Toggle, s'il l'offre ; `choisi`,
/// celui du motif SelectionItem, s'il l'offre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct EtatLu {
    pub coche: Option<i32>,
    pub choisi: Option<bool>,
}

/// Un appel de l'automatisation qui agit sur un élément : `SetFocus`, `Invoke`, `Toggle`, `Select`,
/// ou `SetScrollPercent` vertical, au pourcentage donné.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GesteUia {
    Focaliser,
    Invoquer,
    Basculer,
    Choisir,
    Defiler(u8),
}

/// Une capture : l'image de `fenetre` (le rectangle de la fenêtre à l'écran), en BGRA de haut en
/// bas, le cadre de DWM et la zone cliente à l'écran, s'ils se lisent.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub largeur: u32,
    pub hauteur: u32,
    pub bgra: Vec<u8>,
    pub fenetre: Rect,
    pub cadre: Option<Rect>,
    pub client: Option<Rect>,
}

/// Le poste, tel que le domaine le lit et y agit. La disposition du clavier du fil focalisé
/// (ADR-0006, « Les touches et les textes à taper ») en fait partie, par le super-trait
/// `Disposition`.
pub trait Bureau: Disposition {
    /// L'instant présent, sur une horloge monotone.
    fn maintenant(&mut self) -> Moment;
    /// Attend `duree`.
    fn attendre(&mut self, duree: Duree);
    /// La date et l'heure locales, pour le journal.
    fn date_locale(&mut self) -> DateLocale;
    /// La session de Claude Code (`CLAUDE_CODE_SESSION_ID`), si la variable existe.
    fn session(&mut self) -> Option<String>;
    /// Ouvre le journal en ajout ; une erreur s'il ne s'ouvre pas, tenu par une autre application.
    fn ouvrir_journal(&mut self) -> Result<(), ErreurSysteme>;
    /// Ajoute `ligne`, retour final compris, au journal ouvert.
    fn ajouter_au_journal(&mut self, ligne: &str) -> Result<(), ErreurSysteme>;
    /// Les octets du fichier `chemin`, `max` au plus : la lecture s'arrête là, et le reste du
    /// fichier n'est jamais lu.
    fn lire_fichier(&mut self, chemin: &Path, max: usize) -> Result<Vec<u8>, ErreurSysteme>;
    /// Les octets de l'entrée standard, jusqu'à sa fin ou jusqu'à `max` octets, au premier des deux.
    fn lire_entree(&mut self, max: usize) -> Result<Vec<u8>, ErreurSysteme>;
    /// L'instantané des processus.
    fn processus(&mut self) -> Result<Vec<Processus>, ErreurSysteme>;
    /// Les fenêtres de premier niveau.
    fn fenetres(&mut self) -> Result<Vec<FenetreLue>, ErreurSysteme>;
    /// La fenêtre au premier plan ; `None` si elle est nulle.
    fn premier_plan(&mut self) -> Option<PremierPlan>;
    /// Vrai si la fenêtre `f` est réduite.
    fn est_reduite(&mut self, f: IdFenetre) -> bool;
    /// Prend le verrou des gestes, en attendant au plus `delai`.
    fn prendre_verrou(&mut self, delai: Duree) -> Result<EtatVerrou, ErreurSysteme>;
    /// Les faits qui disent si le poste est verrouillé.
    fn etat_session(&mut self) -> EtatSession;
    /// Le niveau d'intégrité du processus `pid` ; `None` pour `pid` : celui de `pilote` lui-même.
    /// `None` en retour : le niveau ne se lit pas.
    fn niveau_integrite(&mut self, pid: Option<u32>) -> Option<u32>;
    /// Les touches de modification enfoncées, parmi `vk::MODIFICATEURS`.
    fn touches_enfoncees(&mut self) -> Vec<u8>;
    /// Verr. Maj allumée, ou `None` si son état ne se lit pas : le domaine refuse alors.
    fn verr_maj(&mut self) -> Option<bool>;
    /// Restaure la fenêtre `f`, sans attendre qu'elle le soit : `est_reduite` le dit ensuite.
    fn restaurer(&mut self, f: IdFenetre);
    /// Demande le premier plan pour la fenêtre `f`, sans savoir si Windows l'accorde.
    fn demander_premier_plan(&mut self, f: IdFenetre);
    /// Envoie `lot` d'un seul tenant (`SendInput`), et rend le nombre d'événements insérés.
    fn envoyer(&mut self, lot: &[Evenement]) -> u32;
    /// Ouvre le client de l'automatisation, avec ces délais. Aucune autre lecture de
    /// l'automatisation ne la précède.
    fn ouvrir_l_automatisation(&mut self, delais: DelaisUia) -> Result<(), ErreurUia>;
    /// Les éléments de la vue de contrôle sous la fenêtre `f`, `f` en tête (indice 0), en ordre de
    /// document, lus d'un seul tenant, sans valeur ; la couche garde ces éléments jusqu'à la
    /// lecture suivante, et les autres méthodes les nomment par leur indice.
    fn lire_l_arbre(&mut self, f: IdFenetre) -> Result<Vec<ElementLu>, ErreurUia>;
    /// Le focus du système, `None` s'il n'y en a aucun. Son processus, son marquage ou son indice
    /// qui ne se lisent pas font échouer la lecture : jamais une valeur par défaut.
    fn lire_le_focus(&mut self) -> Result<Option<FocusLu>, ErreurUia>;
    /// Le marquage courant de l'élément `i` (`CurrentIsPassword`) : une erreur, jamais `false` par
    /// défaut.
    fn relire_le_marquage(&mut self, i: usize) -> Result<bool, ErreurUia>;
    /// La valeur courante de l'élément `i`, par le motif Value.
    fn lire_la_valeur(&mut self, i: usize) -> Result<String, ErreurUia>;
    /// L'état courant de l'élément `i`.
    fn relire_l_etat(&mut self, i: usize) -> Result<EtatLu, ErreurUia>;
    /// Fait le geste sur l'élément `i`.
    fn agir(&mut self, i: usize, geste: GesteUia) -> Result<(), ErreurUia>;
    /// Vrai si la fenêtre `f` répond dans `delai` (`SendMessageTimeoutW`, `WM_NULL`,
    /// `SMTO_ABORTIFHUNG`).
    fn repond(&mut self, f: IdFenetre, delai: Duree) -> bool;
    /// L'image de la fenêtre `f`.
    fn capturer(&mut self, f: IdFenetre) -> Result<Image, ErreurSysteme>;
    /// Écrit `octets` dans le fichier `chemin`, à la place d'un fichier existant.
    fn ecrire_fichier(&mut self, chemin: &Path, octets: &[u8]) -> Result<(), ErreurSysteme>;
    /// La zone cliente de la fenêtre `f`, à l'écran ; `None` si elle ne se lit pas.
    fn zone_cliente(&mut self, f: IdFenetre) -> Option<Rect>;
    /// La fenêtre de premier niveau sous le point `p` (`GA_ROOT`), son processus et ses
    /// propriétaires ; `None` s'il n'y en a aucune.
    fn fenetre_sous(&mut self, p: Point) -> Option<PremierPlan>;
    /// Le rectangle du bureau virtuel, tous les écrans compris.
    fn bureau_virtuel(&mut self) -> Rect;
    /// Vrai si le réglage de la souris inverse ses boutons.
    fn boutons_inverses(&mut self) -> bool;
    /// Vrai si le fil de `pilote` est sensible au DPI de chaque écran (PMv2) : les coordonnées lues
    /// sont alors des pixels physiques.
    fn sensible_au_dpi(&mut self) -> bool;
}
