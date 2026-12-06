//! L'exécution d'une commande : l'analyse, le journal, puis, pour un geste (`activer`, `touche`,
//! `taper`), les gardes dans leur ordre, l'activation et l'envoi par unités, le premier plan
//! vérifié avant chacune (ADR-0005, « Les gestes et l'ordre des gardes »). Tout se décide ici
//! contre le trait `Bureau`.
//!
//! L'ordre, chaque section citée étant d'ADR-0005 : l'analyse, qui ne lit aucune fenêtre ; le
//! journal, qu'exige toute commande valide ; la fenêtre retenue, avec la liste de refus, puis, si
//! la règle de KeePassXC s'applique, le texte qui porte une tabulation ou une Entrée (« KeePassXC ») ;
//! le verrou des gestes ; le poste verrouillé (« Le poste verrouillé ») ; le niveau d'intégrité de
//! P (« Le niveau d'intégrité se juge par comparaison ») ; les touches enfoncées ; Verr. Maj, pour
//! `taper --comme-au-clavier` seulement ; l'activation (« L'activation ») ; le refus et la règle
//! de KeePassXC rejugés sur W relue ; les touches enfoncées de nouveau ; le calcul de tous les
//! lots ; pour KeePassXC, la réponse de W et l'ouverture de l'automatisation ; puis, pour chaque
//! unité, sa garde (`garder_l_unite`, « Le premier plan accepté ») : le premier plan accepté, le
//! niveau d'un dialogue d'un autre processus, l'arbre et le focus de KeePassXC, une seule relecture
//! du premier plan ; l'envoi et la cadence (« La cadence »). Un refus d'avant l'activation n'a rien
//! restauré, rien demandé, rien envoyé. Les gestes de l'automatisation (`automatisation`)
//! reprennent les positions 3 à 10 (`preparer_le_geste`), puis la garde d'une unité avant chaque
//! appel qui agit ; ceux du pointeur (`pointeur`), les positions 3 à 11, puis la garde de chaque
//! clic ou cran.

use crate::domaine::automatisation::Automatisation;
use crate::domaine::automatisation::Demande;
use crate::domaine::automatisation::automatiser;
use crate::domaine::bureau::Bureau;
use crate::domaine::bureau::Duree;
use crate::domaine::bureau::ElementLu;
use crate::domaine::bureau::ErreurSysteme;
use crate::domaine::bureau::ErreurUia;
use crate::domaine::bureau::EtatSession;
use crate::domaine::bureau::EtatVerrou;
use crate::domaine::bureau::Evenement;
use crate::domaine::bureau::FocusLu;
use crate::domaine::bureau::GesteUia;
use crate::domaine::bureau::Moment;
use crate::domaine::bureau::WTS_ACTIF;
use crate::domaine::bureau::WTS_VERROUILLE;
use crate::domaine::capture::capturer;
use crate::domaine::cli::Cible;
use crate::domaine::cli::Commande;
use crate::domaine::cli::Selecteur;
use crate::domaine::cli::Source;
use crate::domaine::cli::analyser;
use crate::domaine::element::DOCUMENT;
use crate::domaine::element::FENETRE;
use crate::domaine::element::VOLET;
use crate::domaine::fenetre::FenetreLue;
use crate::domaine::fenetre::IdFenetre;
use crate::domaine::fenetre::PremierPlan;
use crate::domaine::fenetre::Retenue;
use crate::domaine::fenetre::accepte;
use crate::domaine::fenetre::aucune_fenetre;
use crate::domaine::fenetre::ligne_de;
use crate::domaine::fenetre::lister;
use crate::domaine::fenetre::refus_du_processus;
use crate::domaine::fenetre::retenir;
use crate::domaine::journal::Appel;
use crate::domaine::journal::ligne;
use crate::domaine::journal::sous_commande;
use crate::domaine::lectures::DOCUMENT_VIDE_MAX;
use crate::domaine::lectures::Lecture;
use crate::domaine::lectures::admis;
use crate::domaine::lectures::lire;
use crate::domaine::lectures::lire_l_arbre;
use crate::domaine::lectures::ouvrir;
use crate::domaine::pointeur::Action;
use crate::domaine::pointeur::Pointage;
use crate::domaine::pointeur::pointer;
use crate::domaine::processus::Processus;
use crate::domaine::processus::sans_exe;
use crate::domaine::refus::fenetre_refusee;
use crate::domaine::refus::keepassxc_dans;
use crate::domaine::selecteur::analyser_le_selecteur;
use crate::domaine::sortie::Arret;
use crate::domaine::sortie::Code;
use crate::domaine::sortie::Issue;
use crate::domaine::sortie::echapper;
use crate::domaine::sortie::echec;
use crate::domaine::sortie::formater;
use crate::domaine::texte::LECTURE_MAX;
use crate::domaine::texte::Unite;
use crate::domaine::texte::admettre;
use crate::domaine::texte::decoder;
use crate::domaine::texte::lot_clavier;
use crate::domaine::texte::lot_unicode;
use crate::domaine::texte::unites;
use crate::domaine::touches::Combinaison;
use crate::domaine::touches::NomTouche;
use crate::domaine::touches::analyser_touche;
use crate::domaine::touches::caractere;
use crate::domaine::touches::evenement;
use crate::domaine::touches::lot_combinaison;
use crate::domaine::touches::lot_touches;
use crate::domaine::touches::refuser_l_interdite;
use crate::domaine::touches::vk;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::panic::AssertUnwindSafe;
use std::panic::catch_unwind;
use std::path::PathBuf;

/// Le délai d'attente du verrou des gestes.
pub const ATTENTE_DU_VERROU: Duree = Duree(5_000);

/// L'attente après chaque unité frappée, avant de vérifier le premier plan pour la suivante
/// (ADR-0005, « La cadence ») : sans elle, des milliers d'événements resteraient en file et
/// partiraient vers une fenêtre qui aurait volé le premier plan après le dernier contrôle.
pub const CADENCE: Duree = Duree(5);

/// La cadence quand la règle de KeePassXC s'applique (ADR-0005, « KeePassXC ») : le focus qu'une
/// tabulation déplace se lit avant l'unité suivante. C'est une limite, que la règle borne sans la
/// fermer.
pub const CADENCE_KEEPASSXC: Duree = Duree(100);

/// Le pas des sondes de la restauration et du premier plan.
const PAS_DES_SONDES: Duree = Duree(100);

/// La plus longue attente d'une fenêtre restaurée.
const RESTAURATION_MAX: Duree = Duree(2_000);

/// La plus longue attente du premier plan, après chaque demande.
const PREMIER_PLAN_MAX: Duree = Duree(1_000);

/// Le pas de la sonde des modificateurs, après l'envoi d'Alt entourant.
const PAS_DES_MODIFICATEURS: Duree = Duree(10);

/// La plus longue attente du relâchement des modificateurs, après l'envoi d'Alt entourant.
const MODIFICATEURS_MAX: Duree = Duree(500);

/// Le seul bureau d'entrée d'un poste déverrouillé.
const BUREAU_PAR_DEFAUT: &str = "Default";

const JOURNAL_INACCESSIBLE: &str = "journal inaccessible : ouvert dans une autre application ?";
const TEXTE_REFUSE_PAR_KEEPASSXC: &str =
    "KeePassXC : un texte qui porte une tabulation ou un saut de ligne est refusé";
pub(crate) const CHANGE: &str = "le premier plan a changé : ";
const FOCUS_ILLISIBLE: &str = "KeePassXC : focus illisible ; ";
const FOCUS_MOT_DE_PASSE: &str = "KeePassXC : focus dans un champ de mot de passe ; ";
const DEPLACEMENT_SEUL: &str =
    "KeePassXC : seules les touches de déplacement passent dans un champ de mot de passe ; ";
const VERROU_OCCUPE: &str = "un autre geste est en cours depuis 5 s";
const POSTE_VERROUILLE: &str = "poste verrouillé";
const NIVEAU_PLUS_HAUT: &str = "fenêtre plus élevée que pilote";
const NIVEAU_ILLISIBLE: &str = "niveau d'intégrité illisible";
const MODIFICATEUR_ENFONCE: &str = "touche de modification enfoncée";
const VERR_MAJ: &str = "Verr. Maj est allumée";
const VERR_MAJ_ILLISIBLE: &str = "Verr. Maj illisible";
const PREMIER_PLAN_REFUSE: &str = "Windows a refusé le premier plan";
const LIGNE_PERDUE: &str = "le journal n'a pas reçu sa ligne";

/// Ce que demande une commande valide, une fois analysée.
enum Travail {
    /// `fenetres` : une lecture, sans verrou ni activation.
    Lister,
    /// `activer`, `touche` ou `taper` : la fenêtre visée, et ce qui s'y frappe, rien pour
    /// `activer`.
    Geste {
        cible: Cible,
        frappe: Option<Frappe>,
    },
    /// `focus`, `arbre`, `trouver`, `valeur` ou `defilables` : une lecture, sans verrou ni
    /// activation.
    Lecture(Lecture),
    /// `capture` : la fenêtre visée et le fichier du PNG, sans verrou ni activation.
    Capture { cible: Cible, sortie: PathBuf },
    /// `focaliser`, `invoquer`, `choisir` ou `defiler` : un geste de l'automatisation.
    Automatisation(Automatisation),
    /// `clic` ou `molette` : un geste du pointeur.
    Pointage(Pointage),
    /// Une sous-commande que clap accepte et que la tranche ne livre pas, par son nom : une
    /// commande valide, qui exige le journal avant de sortir en 64 (ADR-0006, « L'analyse »).
    PasEncoreLivree(&'static str),
}

/// Ce que frappe un geste.
pub(crate) enum Frappe {
    /// `touche` : les combinaisons, dans l'ordre, et le nombre de fois que leur suite se frappe.
    Touches {
        combinaisons: Vec<Combinaison>,
        fois: u32,
    },
    /// `taper` : les unités du texte, et si elles passent par la disposition du clavier.
    Texte {
        unites: Vec<Unite>,
        par_la_disposition: bool,
    },
}

/// L'état du journal pendant une commande.
#[derive(Clone, Copy, Default)]
pub(crate) enum Journal {
    /// Pas encore ouvert : l'analyse n'en a pas besoin.
    #[default]
    PasOuvert,
    /// Ouvert : la commande valide l'a exigé, et il l'a été.
    Ouvert,
    /// Exigé, il ne s'est pas ouvert : aucune ligne ne peut y aller.
    Inaccessible,
}

/// Ce que la ligne du journal garde d'une commande, au fil de son exécution, et si elle a agi sur
/// le poste.
#[derive(Default)]
pub(crate) struct Suivi {
    pub(crate) journal: Journal,
    /// Le nom, sans `.exe`, du processus de la fenêtre retenue : un nom lu du système, jamais un
    /// texte de la ligne de commande.
    pub(crate) processus: Option<String>,
    /// La longueur du texte de `taper`, en caractères : jamais le texte.
    pub(crate) longueur: Option<usize>,
    /// Vrai dès qu'une restauration, une demande du premier plan ou un envoi est parti.
    pub(crate) agi: bool,
}

impl Suivi {
    /// Restaure la fenêtre `f`.
    fn restaurer(&mut self, b: &mut dyn Bureau, f: IdFenetre) {
        self.agi = true;
        b.restaurer(f);
    }

    /// Demande le premier plan pour la fenêtre `f`.
    fn demander(&mut self, b: &mut dyn Bureau, f: IdFenetre) {
        self.agi = true;
        b.demander_premier_plan(f);
    }

    /// Compte le geste, puis agit : l'appel qui agit compte dès avant de partir, même s'il échoue
    /// ou dépasse son délai après avoir agi (ADR-0005, « Le journal », « Après un geste »).
    pub(crate) fn agir(
        &mut self,
        b: &mut dyn Bureau,
        i: usize,
        g: GesteUia,
    ) -> Result<(), ErreurUia> {
        self.agi = true;
        b.agir(i, g)
    }

    /// Envoie `lot` d'un seul tenant (`SendInput`), et rend le nombre d'événements que Windows en a
    /// insérés : tous, aucun quand UIPI le bloque, sans erreur, ou un début du lot. C'est le seul
    /// envoi qui compte comme un geste : le pointeur envoie par lui.
    pub(crate) fn envoyer(&mut self, b: &mut dyn Bureau, lot: &[Evenement]) -> u32 {
        self.agi = true;
        b.envoyer(lot)
    }

    /// Envoie `lot`, le mouvement nul ou l'Alt entourant de l'activation, d'un seul tenant. Un lot
    /// que `SendInput` n'insère pas du tout ne sort pas : UIPI le bloque sans erreur quand une
    /// fenêtre plus élevée a le premier plan, un refus prévisible de Windows et non un échec de
    /// l'outil, et l'activation se juge alors au premier plan relu (1, « Windows a refusé le
    /// premier plan », s'il ne vient pas). Une insertion partielle reste un échec (3), après le
    /// relâchement tenté de ce qu'elle a enfoncé (`insertion_complete`). L'envoi compte comme un
    /// geste dans tous les cas.
    fn envoyer_pour_activer(&mut self, b: &mut dyn Bureau, lot: &[Evenement]) -> Result<(), Arret> {
        match self.envoyer(b, lot) {
            0 => Ok(()),
            inseres => insertion_complete(b, lot, inseres),
        }
    }
}

/// `Ok` si `SendInput` a inséré les `inseres` événements de `lot`, tous ; sinon 3, « SendInput a
/// inséré <k> événements sur <n> ». `SendInput` insère dans l'ordre : une insertion partielle a
/// enfoncé, dans le début inséré du lot, des touches ou des boutons que la fin devait relâcher, et
/// qui resteraient enfoncés pour tout le poste. Leurs relâchements (`relachements`) partent alors
/// d'un seul envoi, sans garde du premier plan, et le message dit combien Windows en a insérés :
/// « ; relâchement : <m> sur <p> ». Une touche ou une unité relâchée ne tape rien. Un bouton
/// relâché agit (il achève un clic, ouvre le menu contextuel), mais il tombe au point que
/// l'enfoncement vient d'atteindre, que la garde de l'unité a jugé ; sans lui, le bouton resterait
/// enfoncé pour tout le poste, et le premier geste de la personne glisserait. Un relâchement qui
/// partirait vers une fenêtre venue entre-temps relève de la fenêtre résiduelle d'une unité
/// (ADR-0005, « Les lots »). Le relâchement est tenté, sans garantie : ce qui a refusé la fin du
/// lot, comme un bureau sécurisé, peut le refuser aussi. Quand le début inséré n'a rien laissé
/// enfoncé, rien ne part, et le message s'arrête à l'envoi.
pub(crate) fn insertion_complete(
    b: &mut dyn Bureau,
    lot: &[Evenement],
    inseres: u32,
) -> Result<(), Arret> {
    let k = usize::try_from(inseres).unwrap_or(usize::MAX);
    if k == lot.len() {
        return Ok(());
    }
    let envoi = format!("SendInput a inséré {inseres} événements sur {}", lot.len());
    let a_relacher = lot
        .get(..k)
        .map(|debut| relachements(debut, &mut |v| b.balayage(v)))
        .unwrap_or_default();
    if a_relacher.is_empty() {
        return Err(echec(&envoi));
    }
    let relaches = b.envoyer(&a_relacher);
    Err(echec(&format!(
        "{envoi} ; relâchement : {relaches} sur {}",
        a_relacher.len()
    )))
}

/// Les relâchements de ce que `debut`, le début inséré d'un lot, a enfoncé sans le relâcher :
/// chaque touche, chaque unité UTF-16 et chaque bouton de la souris restés enfoncés, relâchés dans
/// l'ordre inverse de leur enfoncement, touches et boutons mêlés, une touche avec le balayage et
/// l'extension de son enfoncement. Un déplacement, un cran de molette et le mouvement nul
/// n'enfoncent rien. Quand une Alt, gauche ou droite, est à relâcher, 0xE8, que Windows n'attribue
/// à rien, est d'abord enfoncée puis relâchée : une Alt relâchée seule ouvrirait le mode menu de la
/// fenêtre au premier plan. Cette frappe de 0xE8 relâche aussi 0xE8, si le début l'a laissée
/// enfoncée.
fn relachements(debut: &[Evenement], balayage: &mut dyn FnMut(u8) -> u16) -> Vec<Evenement> {
    let mut enfoncees: Vec<Evenement> = Vec::new();
    for e in debut {
        match *e {
            Evenement::Touche {
                relachee: false, ..
            }
            | Evenement::Unicode {
                relachee: false, ..
            }
            | Evenement::Bouton { relache: false, .. } => enfoncees.push(*e),
            Evenement::Touche { .. } | Evenement::Unicode { .. } | Evenement::Bouton { .. } => {
                if let Some(i) = enfoncees.iter().rposition(|x| meme_touche(x, e)) {
                    enfoncees.remove(i);
                }
            }
            Evenement::SourisNulle | Evenement::Pointeur { .. } | Evenement::Molette { .. } => {}
        }
    }
    let mut lot = Vec::new();
    let alt = |e: &Evenement| matches!(*e, Evenement::Touche { vk, .. } if vk == vk::ALT_G || vk == vk::ALT_D);
    if enfoncees.iter().any(alt) {
        let sans_effet = balayage(vk::SANS_EFFET);
        lot.push(evenement(vk::SANS_EFFET, sans_effet, false));
        lot.push(evenement(vk::SANS_EFFET, sans_effet, true));
        enfoncees.retain(|e| !meme_touche(e, &lot[0]));
    }
    lot.extend(enfoncees.iter().rev().map(|&e| relachee(e)));
    lot
}

/// Vrai si `a` et `b` portent la même touche virtuelle, la même unité UTF-16 ou le même bouton de
/// la souris, enfoncé ou relâché.
fn meme_touche(a: &Evenement, b: &Evenement) -> bool {
    match (*a, *b) {
        (Evenement::Touche { vk: x, .. }, Evenement::Touche { vk: y, .. }) => x == y,
        (Evenement::Unicode { unite: x, .. }, Evenement::Unicode { unite: y, .. }) => x == y,
        (Evenement::Bouton { droit: x, .. }, Evenement::Bouton { droit: y, .. }) => x == y,
        _ => false,
    }
}

/// L'événement `e`, relâché ; tel quel, un événement qui n'enfonce rien.
fn relachee(e: Evenement) -> Evenement {
    match e {
        Evenement::Touche {
            vk, scan, etendue, ..
        } => Evenement::Touche {
            vk,
            scan,
            etendue,
            relachee: true,
        },
        Evenement::Unicode { unite, .. } => Evenement::Unicode {
            unite,
            relachee: true,
        },
        Evenement::Bouton { droit, .. } => Evenement::Bouton {
            droit,
            relache: true,
        },
        Evenement::SourisNulle | Evenement::Pointeur { .. } | Evenement::Molette { .. } => e,
    }
}

/// Exécute la commande que disent `args`, le nom du programme en tête, et rend son issue. Une
/// panique se rattrape : sa ligne va au journal au code 3, et l'issue est la seule erreur
/// « échec du système : panique ». Chaque appel a sa ligne au journal quand il s'ouvre ; une ligne
/// qu'il refuse après un geste fait sortir en 3, sauf si la commande échouait déjà en 3. Une
/// panique pendant l'écriture de cette ligne se rattrape aussi : la ligne est perdue, comme une
/// ligne refusée, et aucune panique ne sort d'ici.
pub fn executer(args: &[OsString], b: &mut dyn Bureau) -> Issue {
    let mut suivi = Suivi::default();
    let issue = catch_unwind(AssertUnwindSafe(|| derouler(args, &mut suivi, &mut *b)))
        .unwrap_or_else(|_| Issue::arret(echec("panique")));
    let code = issue.code;
    let recue = catch_unwind(AssertUnwindSafe(|| {
        journaliser(sous_commande(args), code, &suivi, &mut *b)
    }))
    .unwrap_or(false);
    if !recue && suivi.agi && code != Code::Echec {
        return Issue::arret(echec(LIGNE_PERDUE));
    }
    issue
}

/// Le corps d'`executer`, hors du journal final : l'analyse, puis le journal, qu'exige toute
/// commande valide, puis son travail : `fenetres`, un geste, une lecture (`lectures::lire`), une
/// capture (`capture::capturer`), un geste de l'automatisation (`automatisation::automatiser`), un
/// geste du pointeur (`pointeur::pointer`), ou le 64 d'une sous-commande pas encore livrée.
fn derouler(args: &[OsString], s: &mut Suivi, b: &mut dyn Bureau) -> Issue {
    // 1. L'analyse (ADR-0006, « L'analyse ») : clap, les touches de `touche`, le texte de
    // `taper`. Rien n'y lit une fenêtre, et son refus garde son code, que le journal s'ouvre ou
    // non.
    let travail = match analyser_le_travail(args, s, b) {
        Ok(travail) => travail,
        Err(issue) => return issue,
    };
    // 2. Le journal, qu'exige toute commande valide, avant toute lecture de fenêtre et tout geste.
    if b.ouvrir_journal().is_err() {
        s.journal = Journal::Inaccessible;
        return Issue::arret(Arret::Refus(JOURNAL_INACCESSIBLE.into()));
    }
    s.journal = Journal::Ouvert;
    let fait = match travail {
        Travail::Lister => lister_les_fenetres(b),
        Travail::Geste { cible, frappe } => geste(&cible, frappe.as_ref(), s, b),
        Travail::Lecture(l) => lire(&l, s, b),
        Travail::Capture { cible, sortie } => capturer(&cible, &sortie, s, b),
        Travail::Automatisation(a) => automatiser(&a, s, b),
        Travail::Pointage(p) => pointer(&p, s, b),
        // Une sous-commande pas encore livrée : 64, le journal ouvert, qui reçoit sa ligne.
        Travail::PasEncoreLivree(nom) => Err(Arret::Usage(format!("pas encore livrée : {nom}"))),
    };
    fait.unwrap_or_else(Issue::arret)
}

/// L'analyse : la commande de clap, puis les combinaisons de `touche`, les interdites de tous les
/// arguments jugées avant aucun nom, puis le texte de `taper`, lu, décodé et jugé quelle que soit
/// sa source ; pour `focus`, `--rang` refusé, puis, pour `focus` et `trouver`, le sélecteur sans
/// exiger d'option, pour `valeur` et les gestes de l'automatisation, en l'exigeant. L'aide et la
/// version rendent leur texte, ligne à ligne, au code 0. Une sous-commande que la tranche ne livre
/// pas est une commande valide : elle rend son travail à part, que `derouler` juge après le
/// journal.
fn analyser_le_travail(
    args: &[OsString],
    s: &mut Suivi,
    b: &mut dyn Bureau,
) -> Result<Travail, Issue> {
    let commande = analyser(args).map_err(|aide| match aide.code {
        Code::Fait => Issue::fait(aide.texte.lines().map(String::from).collect()),
        _ => Issue::arret(Arret::Usage(aide.texte)),
    })?;
    match commande {
        Commande::Fenetres => Ok(Travail::Lister),
        Commande::Activer(cible) => Ok(Travail::Geste {
            cible,
            frappe: None,
        }),
        Commande::Touche {
            cible,
            touches,
            fois,
        } => {
            // Les interdites de tous les arguments, puis les noms : une touche inconnue placée
            // avant une interdite ne la cache pas (1 avant 64).
            for t in &touches {
                refuser_l_interdite(t).map_err(Issue::arret)?;
            }
            let combinaisons = touches
                .iter()
                .map(|t| analyser_touche(t))
                .collect::<Result<Vec<Combinaison>, Arret>>()
                .map_err(Issue::arret)?;
            Ok(Travail::Geste {
                cible,
                frappe: Some(Frappe::Touches { combinaisons, fois }),
            })
        }
        Commande::Taper {
            cible,
            source,
            comme_au_clavier,
        } => {
            let texte = lire_le_texte(source, b).map_err(Issue::arret)?;
            s.longueur = Some(texte.chars().count());
            Ok(Travail::Geste {
                cible,
                frappe: Some(Frappe::Texte {
                    unites: unites(&texte),
                    par_la_disposition: comme_au_clavier,
                }),
            })
        }
        Commande::Focus {
            cible,
            selecteur,
            attendre,
        } => {
            if selecteur.rang.is_some() {
                return Err(Issue::arret(Arret::Usage(
                    "options incompatibles : --rang <RANG>".into(),
                )));
            }
            analyser_le_selecteur(&selecteur, false).map_err(Issue::arret)?;
            Ok(Travail::Lecture(Lecture::Focus {
                cible,
                selecteur,
                attendre,
            }))
        }
        Commande::Arbre {
            cible,
            max,
            dans,
            attendre,
        } => Ok(Travail::Lecture(Lecture::Arbre {
            cible,
            max,
            dans,
            attendre,
        })),
        Commande::Trouver {
            cible,
            selecteur,
            attendre,
        } => {
            analyser_le_selecteur(&selecteur, false).map_err(Issue::arret)?;
            Ok(Travail::Lecture(Lecture::Trouver {
                cible,
                selecteur,
                attendre,
            }))
        }
        Commande::Valeur {
            cible,
            selecteur,
            egale,
            attendre,
        } => {
            analyser_le_selecteur(&selecteur, true).map_err(Issue::arret)?;
            Ok(Travail::Lecture(Lecture::Valeur {
                cible,
                selecteur,
                egale,
                attendre,
            }))
        }
        Commande::Defilables(cible) => Ok(Travail::Lecture(Lecture::Defilables(cible))),
        Commande::Capture { cible, sortie } => Ok(Travail::Capture { cible, sortie }),
        Commande::Focaliser { cible, selecteur } => {
            automatisation(cible, selecteur, Demande::Focaliser)
        }
        Commande::Invoquer { cible, selecteur } => {
            automatisation(cible, selecteur, Demande::Invoquer)
        }
        Commande::Choisir { cible, selecteur } => {
            automatisation(cible, selecteur, Demande::Choisir)
        }
        Commande::Defiler {
            cible,
            selecteur,
            a,
        } => automatisation(cible, selecteur, Demande::Defiler(a)),
        Commande::Clic {
            cible,
            x,
            y,
            double,
            droit,
        } => Ok(Travail::Pointage(Pointage {
            cible,
            x,
            y,
            action: Action::Clic { double, droit },
        })),
        Commande::Molette { cible, x, y, crans } => Ok(Travail::Pointage(Pointage {
            cible,
            x,
            y,
            action: Action::Molette(crans),
        })),
        autre => Ok(Travail::PasEncoreLivree(autre.nom())),
    }
}

/// Le travail d'un geste de l'automatisation, son sélecteur jugé en exigeant une option.
fn automatisation(cible: Cible, selecteur: Selecteur, demande: Demande) -> Result<Travail, Issue> {
    analyser_le_selecteur(&selecteur, true).map_err(Issue::arret)?;
    Ok(Travail::Automatisation(Automatisation {
        cible,
        selecteur,
        demande,
    }))
}

/// Le texte de `taper` : `--texte` jugé (`admettre`) ; un fichier ou l'entrée standard, lus
/// `LECTURE_MAX` octets au plus, décodés et jugés (`decoder`). Une lecture ratée est un usage (64),
/// le chemin échappé.
fn lire_le_texte(source: Source, b: &mut dyn Bureau) -> Result<String, Arret> {
    match source {
        Source::Texte(texte) => admettre(texte),
        Source::Fichier(chemin) => {
            let octets = b.lire_fichier(&chemin, LECTURE_MAX).map_err(|_| {
                Arret::Usage(format!(
                    "fichier illisible : {}",
                    echapper(&chemin.display().to_string())
                ))
            })?;
            decoder(&octets)
        }
        Source::Entree => {
            let octets = b
                .lire_entree(LECTURE_MAX)
                .map_err(|_| Arret::Usage("entrée standard illisible".into()))?;
            decoder(&octets)
        }
    }
}

/// Les fenêtres, puis l'instantané des processus, lu après elles : il voit ainsi chaque processus
/// d'une fenêtre lue. Une lecture ratée sort en 3, son texte échappé.
pub(crate) fn lire_fenetres_et_processus(
    b: &mut dyn Bureau,
) -> Result<(Vec<FenetreLue>, Vec<Processus>), Arret> {
    let fenetres = b.fenetres().map_err(echec_systeme)?;
    let tous = b.processus().map_err(echec_systeme)?;
    Ok((fenetres, tous))
}

/// `fenetres` : les lignes des fenêtres candidates, sans verrou ni activation.
fn lister_les_fenetres(b: &mut dyn Bureau) -> Result<Issue, Arret> {
    let (fenetres, tous) = lire_fenetres_et_processus(b)?;
    let pp = b.premier_plan();
    Ok(Issue::fait(
        lister(&fenetres, &tous, pp.as_ref())
            .iter()
            .map(formater)
            .collect(),
    ))
}

/// Ce que rendent les positions 3 à 10 de l'ordre des gardes, communes à tout geste qui vise une
/// fenêtre : la retenue, W relue après l'activation et l'instantané lu avec elle, le premier plan
/// accepté que l'activation rend, les PID dont le niveau est jugé (P), et si la règle de KeePassXC
/// s'applique, à la retenue ou au rejugement.
pub(crate) struct Prepare {
    pub r: Retenue,
    pub w: FenetreLue,
    pub tous: Vec<Processus>,
    pub pp: PremierPlan,
    pub juges: BTreeSet<u32>,
    pub keepassxc: bool,
}

/// Les positions 3 à 10 de l'ordre des gardes, communes à tout geste qui vise une fenêtre : la
/// fenêtre retenue et la liste de refus, puis, si la règle de KeePassXC s'applique, le texte de
/// `frappe` ; le verrou ; le poste verrouillé ; le niveau de P ; les touches enfoncées ; Verr. Maj,
/// pour `taper --comme-au-clavier` ; l'activation ; le refus et la règle de KeePassXC rejugés sur W
/// relue. Le journal nomme le processus de W.
pub(crate) fn preparer_le_geste(
    cible: &Cible,
    frappe: Option<&Frappe>,
    s: &mut Suivi,
    b: &mut dyn Bureau,
) -> Result<Prepare, Arret> {
    // 3. La fenêtre retenue, la liste de refus comprise, puis la règle de KeePassXC.
    let (fenetres, tous) = lire_fenetres_et_processus(b)?;
    let r = retenir(cible, &fenetres, &tous)?;
    s.processus = Some(sans_exe(&r.processus.nom).to_string());
    let mut keepassxc = keepassxc_dans(&r.fenetre, &tous);
    refuser_le_texte(keepassxc, frappe)?;
    // 4. Le verrou des gestes.
    match b.prendre_verrou(ATTENTE_DU_VERROU).map_err(echec_systeme)? {
        EtatVerrou::Occupe => return Err(Arret::Refus(VERROU_OCCUPE.into())),
        EtatVerrou::Pris | EtatVerrou::Repris => {}
    }
    // 5. Le poste verrouillé.
    if poste_verrouille(&b.etat_session()) {
        return Err(Arret::Refus(POSTE_VERROUILLE.into()));
    }
    // 6. Le niveau d'intégrité de P, qui ne se rejuge plus.
    let mut juges = BTreeSet::new();
    juger_le_niveau_de(r.processus.pid, &mut juges, b)?;
    // 7. Les touches enfoncées.
    exiger_les_modificateurs_relaches(b)?;
    // 8. Verr. Maj, pour `taper --comme-au-clavier` seulement : allumée ou illisible, refus.
    let par_la_disposition = matches!(
        frappe,
        Some(Frappe::Texte {
            par_la_disposition: true,
            ..
        })
    );
    if par_la_disposition {
        match b.verr_maj() {
            Some(false) => {}
            Some(true) => return Err(Arret::Refus(VERR_MAJ.into())),
            None => return Err(Arret::Refus(VERR_MAJ_ILLISIBLE.into())),
        }
    }
    // 9. L'activation.
    let pp = activer(&r, s, b)?;
    // 10. Le refus et la règle de KeePassXC, rejugés sur W relue : une restauration montre des
    // enfants qu'une fenêtre réduite cachait. `activer` s'arrête là, avec la ligne de W : rien ne
    // se frappe après lui ; un geste de l'automatisation poursuit par la réponse de W.
    let (w, tous) = rejuger(cible, &r, b)?;
    keepassxc = keepassxc || keepassxc_dans(&w, &tous);
    refuser_le_texte(keepassxc, frappe)?;
    Ok(Prepare {
        r,
        w,
        tous,
        pp,
        juges,
        keepassxc,
    })
}

/// Un geste du clavier, de la fenêtre retenue au dernier envoi : les positions 3 à 10
/// (`preparer_le_geste`), puis, pour `touche` et `taper`, les suivantes ; `activer` s'arrête à 10,
/// avec la ligne de W.
fn geste(
    cible: &Cible,
    frappe: Option<&Frappe>,
    s: &mut Suivi,
    b: &mut dyn Bureau,
) -> Result<Issue, Arret> {
    let Prepare {
        r,
        w,
        tous,
        pp,
        juges,
        keepassxc,
    } = preparer_le_geste(cible, frappe, s, b)?;
    let Some(frappe) = frappe else {
        return Ok(Issue::fait(vec![formater(&ligne_de(
            &w,
            &tous,
            pp.id == w.id,
        ))]));
    };
    // 11. Les touches enfoncées, de nouveau.
    exiger_les_modificateurs_relaches(b)?;
    // 12. Tous les lots, avant le premier envoi : un caractère refusé n'en laisse partir aucun.
    let lots = calculer_les_lots(frappe, b)?;
    let permises = permises_dans_un_champ(frappe);
    let refus_du_champ = match frappe {
        Frappe::Touches { .. } => DEPLACEMENT_SEUL,
        Frappe::Texte { .. } => FOCUS_MOT_DE_PASSE,
    };
    // Après 12, pour KeePassXC : la réponse de W et l'ouverture de l'automatisation.
    if keepassxc {
        ouvrir(r.fenetre.id, b)?;
    }
    let cadence = if keepassxc {
        CADENCE_KEEPASSXC
    } else {
        CADENCE
    };
    let mut g = Garde {
        r,
        juges,
        keepassxc,
        arbre_de: None,
        arbre: Vec::new(),
    };
    // 13. Pour chaque unité : sa garde (`garder_l_unite`), l'envoi, la cadence. Un envoi que
    // Windows n'insère pas du tout se juge au premier plan relu : UIPI bloque sans erreur l'envoi
    // vers une fenêtre plus élevée qui vient de prendre le premier plan, un refus prévisible de
    // Windows, et non un échec de l'outil. Le premier plan encore accepté, l'échec reste 3.
    for (parties, lot) in lots.iter().enumerate() {
        let refus = |tete: &str| {
            Arret::Refus(format!(
                "{tete}{parties} unités sur {} sont parties",
                lots.len()
            ))
        };
        match garder_l_unite(&mut g, b, None)? {
            Avant::Change => return Err(refus(CHANGE)),
            Avant::FocusIllisible => return Err(refus(FOCUS_ILLISIBLE)),
            Avant::Part { motdepasse: true } if !permises[parties] => {
                return Err(refus(refus_du_champ));
            }
            Avant::Part { .. } => {}
        }
        let inseres = s.envoyer(b, lot);
        if inseres == 0 && premier_plan_accepte(&g.r, b)?.is_none() {
            return Err(refus(CHANGE));
        }
        insertion_complete(b, lot, inseres)?;
        b.attendre(cadence);
    }
    Ok(Issue::fait(Vec::new()))
}

/// Le texte de `taper` refusé quand la règle de KeePassXC s'applique (ADR-0005, « KeePassXC ») :
/// une de ses unités est une tabulation ou une Entrée, qu'un saut de ligne, un CR seul ou un CR LF
/// donnent. Il se juge sur les unités, celles qui partiraient.
fn refuser_le_texte(keepassxc: bool, frappe: Option<&Frappe>) -> Result<(), Arret> {
    match frappe {
        Some(Frappe::Texte { unites, .. })
            if keepassxc
                && unites
                    .iter()
                    .any(|u| matches!(u, Unite::Tab | Unite::Entree)) =>
        {
            Err(Arret::Refus(TEXTE_REFUSE_PAR_KEEPASSXC.into()))
        }
        _ => Ok(()),
    }
}

/// Pour chaque lot de `frappe`, dans l'ordre de `calculer_les_lots`, s'il peut partir quand le
/// focus de KeePassXC est dans un champ de mot de passe : pour `touche`, une touche de déplacement
/// nue (Tab, Maj+Tab, les flèches, Debut, Fin, PageHaut, PageBas, Echap) ; pour `taper`, aucun.
fn permises_dans_un_champ(frappe: &Frappe) -> Vec<bool> {
    match frappe {
        Frappe::Touches { combinaisons, fois } => {
            let suite: Vec<bool> = combinaisons.iter().map(deplacement_nu).collect();
            let mut permises = Vec::new();
            for _ in 0..*fois {
                permises.extend(suite.iter().copied());
            }
            permises
        }
        Frappe::Texte { unites, .. } => vec![false; unites.len()],
    }
}

/// Vrai si `c` est une touche de déplacement, sans Ctrl ni Alt, et sans Maj sauf pour Tab.
fn deplacement_nu(c: &Combinaison) -> bool {
    !c.ctrl
        && !c.alt
        && match c.touche {
            NomTouche::Tab => true,
            NomTouche::Haut
            | NomTouche::Bas
            | NomTouche::Gauche
            | NomTouche::Droite
            | NomTouche::Debut
            | NomTouche::Fin
            | NomTouche::PageHaut
            | NomTouche::PageBas
            | NomTouche::Echap => !c.maj,
            _ => false,
        }
}

/// Ce que la garde d'une unité garde d'une unité à l'autre : la retenue, les PID dont le niveau
/// est jugé (P d'emblée), si la règle de KeePassXC s'applique, et le dernier arbre lu pour elle, et
/// de quelle fenêtre.
pub(crate) struct Garde {
    pub r: Retenue,
    pub juges: BTreeSet<u32>,
    pub keepassxc: bool,
    pub arbre_de: Option<IdFenetre>,
    pub arbre: Vec<ElementLu>,
}

/// L'issue de la garde : l'unité part (le focus de KeePassXC dans un champ de mot de passe, ou
/// non) ; le premier plan n'est plus accepté, ou a changé entre (a) et (c) ; le focus de KeePassXC
/// illisible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Avant {
    Part { motdepasse: bool },
    Change,
    FocusIllisible,
}

/// Les lectures propres à un geste, faites entre le premier plan accepté et sa relecture : elles
/// rendent le PID de la fenêtre sous le point, P compris.
pub(crate) type Entre<'a> =
    &'a mut dyn FnMut(&PremierPlan, &[Processus], &mut dyn Bureau) -> Result<u32, Arret>;

/// La garde d'une unité (ADR-0005, « Le premier plan accepté ») : (a) le premier plan accepté,
/// sa lecture, l'instantané des processus et sa relecture (`premier_plan_et_instantane`) ; (b) les
/// lectures d'entre-deux, chacune seulement si elle a lieu d'être : `entre`, s'il est donné ; le
/// niveau de chaque PID pas encore jugé, celui du premier plan et celui qu'`entre` rend ; pour
/// KeePassXC, l'arbre de la fenêtre au premier plan, lu à la première unité et chaque fois que
/// cette fenêtre change, puis le focus ; (c) si (b) a lu quoi que ce soit, une seule lecture du
/// premier plan, qui doit égaler la dernière de (a), chaîne des propriétaires comprise. Le même
/// HWND, le même PID et la même chaîne disent que la fenêtre et son processus vivent encore : le
/// jugement de (a) sur son instantané tient, sans un nouvel instantané qui séparerait (b) de
/// l'envoi. Rien ne se lit après (c) : l'envoi, ou l'appel, la suit.
pub(crate) fn garder_l_unite(
    g: &mut Garde,
    b: &mut dyn Bureau,
    entre: Option<Entre<'_>>,
) -> Result<Avant, Arret> {
    let Some((pp, tous)) = premier_plan_et_instantane(&g.r, b)? else {
        return Ok(Avant::Change);
    };
    let mut lu = false;
    let mut a_juger = vec![pp.pid];
    if let Some(entre) = entre {
        a_juger.push(entre(&pp, &tous, b)?);
        lu = true;
    }
    for pid in a_juger {
        if !g.juges.contains(&pid) {
            lu = true;
            juger_le_niveau_de(pid, &mut g.juges, b)?;
        }
    }
    let mut avant = Avant::Part { motdepasse: false };
    if g.keepassxc {
        lu = true;
        if g.arbre_de != Some(pp.id) {
            let fin = Moment(b.maintenant().0.saturating_add(DOCUMENT_VIDE_MAX.0));
            g.arbre = lire_l_arbre(pp.id, fin, &admis(&g.r, &tous), b)?;
            g.arbre_de = Some(pp.id);
        }
        avant = juger_le_focus(&g.arbre, b.lire_le_focus());
    }
    if lu && b.premier_plan().as_ref() != Some(&pp) {
        return Ok(Avant::Change);
    }
    Ok(avant)
}

/// Le focus de KeePassXC, jugé sur l'arbre lu de la fenêtre au premier plan, et non sur son
/// processus : illisible s'il ne se lit pas, s'il n'y en a aucun, s'il n'est pas un élément de
/// l'arbre lu (indice nul ou au-delà), s'il est sur la fenêtre lue elle-même (indice 0), sur un
/// élément écarté, ou sur un élément de type `Window`, `Pane` ou `Document`, que le focus du
/// système touche juste après une activation, avant que l'application le rende à son champ. Sinon,
/// l'unité part, dans un champ de mot de passe si le focus lu ou l'arbre le marquent.
fn juger_le_focus(arbre: &[ElementLu], focus: Result<Option<FocusLu>, ErreurUia>) -> Avant {
    let Ok(Some(f)) = focus else {
        return Avant::FocusIllisible;
    };
    match f.indice.filter(|&i| i != 0).and_then(|i| arbre.get(i)) {
        Some(e) if !e.hors && ![FENETRE, VOLET, DOCUMENT].contains(&e.genre) => Avant::Part {
            motdepasse: f.motdepasse || e.motdepasse,
        },
        _ => Avant::FocusIllisible,
    }
}

/// Vrai si le poste est verrouillé (ADR-0005, « Le poste verrouillé ») : le bureau d'entrée n'est
/// pas `Default` ou ne se lit pas ; les drapeaux lus disent « verrouillé » ; l'état lu n'est pas
/// « actif ». Des drapeaux inconnus ou illisibles, et un état illisible, ne verrouillent pas à eux
/// seuls.
fn poste_verrouille(s: &EtatSession) -> bool {
    s.bureau_d_entree.as_deref() != Some(BUREAU_PAR_DEFAUT)
        || s.drapeaux == Some(WTS_VERROUILLE)
        || s.etat.is_some_and(|etat| etat != WTS_ACTIF)
}

/// Le niveau d'intégrité du processus `pid` comparé à celui de `pilote`, s'il n'est pas déjà dans
/// `juges` (ADR-0005, « Le niveau d'intégrité se juge par comparaison ») : refus s'il dépasse celui
/// de `pilote`, ou si l'un des deux ne se lit pas ; sinon, `pid` rejoint `juges`, et ne se relit
/// plus de la commande. P s'y juge à la position 6, puis tout autre processus qui tient la fenêtre
/// au premier plan accepté, ou, pour le pointeur, la fenêtre sous le point.
pub(crate) fn juger_le_niveau_de(
    pid: u32,
    juges: &mut BTreeSet<u32>,
    b: &mut dyn Bureau,
) -> Result<(), Arret> {
    if juges.contains(&pid) {
        return Ok(());
    }
    let cible = b.niveau_integrite(Some(pid));
    let pilote = b.niveau_integrite(None);
    match (cible, pilote) {
        (Some(cible), Some(pilote)) if cible > pilote => Err(Arret::Refus(NIVEAU_PLUS_HAUT.into())),
        (Some(_), Some(_)) => {
            juges.insert(pid);
            Ok(())
        }
        _ => Err(Arret::Refus(NIVEAU_ILLISIBLE.into())),
    }
}

/// Refus si une touche de modification est enfoncée : elle s'ajouterait à chaque touche frappée, ou
/// ferait d'un clic un clic modifié.
pub(crate) fn exiger_les_modificateurs_relaches(b: &mut dyn Bureau) -> Result<(), Arret> {
    if b.touches_enfoncees().is_empty() {
        Ok(())
    } else {
        Err(Arret::Refus(MODIFICATEUR_ENFONCE.into()))
    }
}

/// L'activation de W (ADR-0005, « L'activation »), qui rend le premier plan accepté. Une fenêtre
/// réduite se restaure, puis se sonde jusqu'à ne plus l'être : la restauration part sans attendre
/// la fenêtre (`ShowWindowAsync`), dont le retour ne dit pas qu'elle est faite. Rien de plus si le
/// premier plan est accepté. Sinon, un mouvement de souris nul, la demande, une sonde ; puis, en un
/// seul envoi, Alt gauche entourant 0xE8, que Windows n'attribue à rien, sans jamais frapper Alt
/// seule, qui ouvrirait le mode menu d'une fenêtre Win32 ; une sonde du relâchement des
/// modificateurs, refus sans demande s'ils restent enfoncés ; la demande, une sonde ; sinon, refus.
/// Un de ces deux envois que `SendInput` n'insère pas du tout ne fait pas sortir : l'activation
/// suit son cours et se juge au premier plan relu ; inséré en partie, il sort en 3, après le
/// relâchement tenté (`Suivi::envoyer_pour_activer`).
fn activer(r: &Retenue, s: &mut Suivi, b: &mut dyn Bureau) -> Result<PremierPlan, Arret> {
    let w = r.fenetre.id;
    let refus = || Arret::Refus(PREMIER_PLAN_REFUSE.into());
    if b.est_reduite(w) {
        s.restaurer(b, w);
        let restauree = sonder(b, PAS_DES_SONDES, RESTAURATION_MAX, |b: &mut dyn Bureau| {
            Ok((!b.est_reduite(w)).then_some(()))
        })?;
        if restauree.is_none() {
            return Err(refus());
        }
    }
    if let Some(pp) = premier_plan_accepte(r, b)? {
        return Ok(pp);
    }
    s.envoyer_pour_activer(b, &[Evenement::SourisNulle])?;
    s.demander(b, w);
    if let Some(pp) = attendre_le_premier_plan(r, b)? {
        return Ok(pp);
    }
    let alt = lot_touches(&[vk::ALT_G, vk::SANS_EFFET], &mut |v| b.balayage(v));
    s.envoyer_pour_activer(b, &alt)?;
    let relaches = sonder(
        b,
        PAS_DES_MODIFICATEURS,
        MODIFICATEURS_MAX,
        |b: &mut dyn Bureau| Ok(b.touches_enfoncees().is_empty().then_some(())),
    )?;
    if relaches.is_none() {
        return Err(Arret::Refus(MODIFICATEUR_ENFONCE.into()));
    }
    s.demander(b, w);
    attendre_le_premier_plan(r, b)?.ok_or_else(refus)
}

/// Le premier plan, s'il est accepté pour la retenue `r` (ADR-0005, « Le premier plan accepté »),
/// jugé sur l'instantané des processus relu juste après lui. L'instantané prend du temps sur le
/// vrai poste : le premier plan se relit après lui, et doit être le même qu'avant. C'est cette
/// dernière lecture qui se juge et se rend, pour que l'envoi qui suit parte juste après elle : une
/// fenêtre qui prend le premier plan pendant l'instantané ne reçoit rien.
fn premier_plan_accepte(r: &Retenue, b: &mut dyn Bureau) -> Result<Option<PremierPlan>, Arret> {
    Ok(premier_plan_et_instantane(r, b)?.map(|(pp, _)| pp))
}

/// Le premier plan accepté pour `r`, avec l'instantané des processus qu'il a lu (ADR-0005, « Le
/// premier plan accepté ») : `premier_plan_accepte`, qui reste privée, le rend sans l'instantané.
/// `focus` borne l'arbre qu'il lit sur cet instantané.
pub(crate) fn premier_plan_et_instantane(
    r: &Retenue,
    b: &mut dyn Bureau,
) -> Result<Option<(PremierPlan, Vec<Processus>)>, Arret> {
    let avant = b.premier_plan();
    let tous = b.processus().map_err(echec_systeme)?;
    let apres = b.premier_plan();
    Ok(apres
        .filter(|pp| avant.as_ref() == Some(pp) && accepte(Some(pp), r, &tous))
        .map(|pp| (pp, tous)))
}

/// La sonde du premier plan après une demande : toutes les 100 ms, 1 s au plus.
fn attendre_le_premier_plan(r: &Retenue, b: &mut dyn Bureau) -> Result<Option<PremierPlan>, Arret> {
    sonder(b, PAS_DES_SONDES, PREMIER_PLAN_MAX, |b: &mut dyn Bureau| {
        premier_plan_accepte(r, b)
    })
}

/// Une sonde bornée : `lire` tout de suite, puis après chaque `pas`, tant que moins de `borne` s'est
/// écoulé depuis le début ; la première valeur lue, ou `None` à la borne. Le temps est celui de
/// `maintenant`, si bien qu'une lecture lente compte dans la borne ; la dernière attente s'arrête à
/// la borne, si bien qu'une borne qui n'est pas un multiple de `pas` n'est pas dépassée.
pub(crate) fn sonder<T>(
    b: &mut dyn Bureau,
    pas: Duree,
    borne: Duree,
    mut lire: impl FnMut(&mut dyn Bureau) -> Result<Option<T>, Arret>,
) -> Result<Option<T>, Arret> {
    let debut = b.maintenant();
    loop {
        if let Some(valeur) = lire(b)? {
            return Ok(Some(valeur));
        }
        let ecoule = b.maintenant().0.saturating_sub(debut.0);
        if ecoule >= borne.0 {
            return Ok(None);
        }
        b.attendre(Duree(pas.0.min(borne.0.saturating_sub(ecoule))));
    }
}

/// W relue après l'activation, et l'instantané des processus relu après elle : la fenêtre de même
/// HWND et de même processus que W, absente sinon (2). Le refus s'y rejuge : une restauration
/// montre des enfants qu'une fenêtre réduite cachait. Les messages sont ceux de la retenue
/// (`aucune_fenetre`, `refus_du_processus`).
fn rejuger(
    cible: &Cible,
    r: &Retenue,
    b: &mut dyn Bureau,
) -> Result<(FenetreLue, Vec<Processus>), Arret> {
    let (fenetres, tous) = lire_fenetres_et_processus(b)?;
    let w = fenetres
        .into_iter()
        .find(|f| f.id == r.fenetre.id && f.pid == r.fenetre.pid)
        .ok_or_else(|| aucune_fenetre(cible))?;
    if let Some(nom) = fenetre_refusee(&w, &tous) {
        return Err(refus_du_processus(&nom));
    }
    Ok((w, tous))
}

/// Les lots de la frappe, un par unité, dans l'ordre : pour `touche`, la suite des combinaisons,
/// `fois` fois ; pour `taper`, chaque unité, par la disposition du clavier ou en UTF-16.
fn calculer_les_lots(frappe: &Frappe, b: &mut dyn Bureau) -> Result<Vec<Vec<Evenement>>, Arret> {
    match frappe {
        Frappe::Touches { combinaisons, fois } => {
            let suite = combinaisons
                .iter()
                .map(|c| lot_de_combinaison(c, b))
                .collect::<Result<Vec<_>, Arret>>()?;
            let mut lots = Vec::new();
            for _ in 0..*fois {
                lots.extend(suite.iter().cloned());
            }
            Ok(lots)
        }
        Frappe::Texte {
            unites,
            par_la_disposition: true,
        } => unites
            .iter()
            .map(|&u| lot_clavier(caractere_de(u), b))
            .collect(),
        Frappe::Texte {
            unites,
            par_la_disposition: false,
        } => Ok(unites
            .iter()
            .map(|&u| lot_unicode(u, &mut |v| b.balayage(v)))
            .collect()),
    }
}

/// Le lot d'une combinaison : par sa touche virtuelle ; `barre` et `interrogation`, qui n'en ont
/// pas, par la disposition du clavier. Un tel caractère nommé s'écrit seul : la disposition choisit
/// elle-même les modificateurs qui le produisent, et Ctrl, Maj ou Alt demandés en plus en feraient
/// un autre caractère ou un raccourci. Accompagné de l'un d'eux, il rend l'arrêt d'`analyser_touche`,
/// qui le refuse déjà : 64, « touche inconnue : <combinaison> ».
fn lot_de_combinaison(c: &Combinaison, b: &mut dyn Bureau) -> Result<Vec<Evenement>, Arret> {
    match (vk(c.touche), caractere(c.touche)) {
        (Some(v), _) => Ok(lot_combinaison(c, v, &mut |x| b.balayage(x))),
        (None, Some(car)) if c.ctrl || c.maj || c.alt => Err(Arret::Usage(format!(
            "touche inconnue : {}",
            nom_du_caractere_nomme(c, car)
        ))),
        (None, Some(car)) => lot_clavier(car, b),
        // Aucune touche nommée n'est sans l'une et l'autre : ce bras ferme le `match`.
        (None, None) => Err(echec("touche sans touche virtuelle ni caractère")),
    }
}

/// La combinaison `c`, dont la touche est le caractère nommé `car`, écrite comme sur la ligne de
/// commande : ses modificateurs dans l'ordre Ctrl, Maj, Alt, puis `barre` pour `/`, `interrogation`
/// pour `?`.
fn nom_du_caractere_nomme(c: &Combinaison, car: char) -> String {
    let mut morceaux: Vec<&str> = [(c.ctrl, "Ctrl"), (c.maj, "Maj"), (c.alt, "Alt")]
        .into_iter()
        .filter(|&(demande, _)| demande)
        .map(|(_, nom)| nom)
        .collect();
    morceaux.push(if car == '/' { "barre" } else { "interrogation" });
    morceaux.join("+")
}

/// Le caractère qu'une unité frappe par la disposition : `\n` pour Entrée, `\t` pour Tab.
fn caractere_de(u: Unite) -> char {
    match u {
        Unite::Entree => '\n',
        Unite::Tab => '\t',
        Unite::Caractere(c) => c,
    }
}

/// La ligne du journal de la commande, si le journal s'ouvre ; vrai si elle y est parvenue. Un
/// journal exigé et inaccessible ne se rouvre pas ; un journal que l'analyse n'a pas exigé s'ouvre
/// ici.
fn journaliser(sous: &'static str, code: Code, s: &Suivi, b: &mut dyn Bureau) -> bool {
    let ouvert = match s.journal {
        Journal::Inaccessible => false,
        Journal::Ouvert => true,
        Journal::PasOuvert => b.ouvrir_journal().is_ok(),
    };
    if !ouvert {
        return false;
    }
    let session = b.session();
    let appel = Appel {
        date: b.date_locale(),
        session: session.as_deref(),
        sous_commande: sous,
        processus: s.processus.as_deref(),
        code,
        longueur: s.longueur,
    };
    b.ajouter_au_journal(&ligne(&appel)).is_ok()
}

/// L'échec d'une lecture ou d'une action du système, son texte échappé : il tient en une ligne.
pub(crate) fn echec_systeme(e: ErreurSysteme) -> Arret {
    echec(&echapper(&e.0))
}

/// Les aides des tests du domaine, que les tests de chaque module emploient.
#[cfg(test)]
pub(crate) mod essai {
    use super::executer;
    use crate::domaine::cli::essai::a;
    use crate::domaine::element::ElementLu;
    use crate::domaine::element::FENETRE;
    use crate::domaine::element::essai::e;
    use crate::domaine::faux::AppelFaux;
    use crate::domaine::faux::DEBUT;
    use crate::domaine::faux::FauxBureau;
    use crate::domaine::fenetre::essai::f;
    use crate::domaine::fenetre::essai::p;
    use crate::domaine::sortie::Issue;

    /// `executer` sur les arguments de `s`, `pilote` en tête, puis la vérification que le faux n'a
    /// vu aucune lecture de l'automatisation avant son ouverture.
    pub(crate) fn x(b: &mut FauxBureau, s: &str) -> Issue {
        let issue = executer(&a(s), b);
        assert!(
            !b.ordre_rompu,
            "lecture de l'automatisation avant son ouverture"
        );
        issue
    }

    /// Vrai si le faux bureau n'a reçu ni `Restaurer`, ni `Demande`, ni `Envoi`, ni `Agir`.
    pub(crate) fn aucun_geste(b: &FauxBureau) -> bool {
        gestes(b).is_empty()
    }

    /// Les `Restaurer`, `Demande`, `Envoi` et `Agir` reçus, dans l'ordre.
    pub(crate) fn gestes(b: &FauxBureau) -> Vec<AppelFaux> {
        b.appels
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    AppelFaux::Restaurer(_)
                        | AppelFaux::Demande(_)
                        | AppelFaux::Envoi(_)
                        | AppelFaux::Agir(..)
                )
            })
            .cloned()
            .collect()
    }

    /// Vrai si le faux bureau a reçu un appel que `quoi` reconnaît.
    pub(crate) fn appele(b: &FauxBureau, quoi: fn(&AppelFaux) -> bool) -> bool {
        b.appels.iter().any(quoi)
    }

    /// Le nombre d'appels égaux à `appel`.
    pub(crate) fn compte(b: &FauxBureau, appel: &AppelFaux) -> usize {
        b.appels.iter().filter(|a| *a == appel).count()
    }

    /// Le temps simulé écoulé depuis le début.
    pub(crate) fn ecoule(b: &FauxBureau) -> u64 {
        b.temps - DEBUT
    }

    /// Le poste de la tranche 1 : explorer (50), qui a lancé KeePassXC (60), dont la fenêtre 7 est
    /// titrée.
    pub(crate) fn avec_keepassxc_par_explorer() -> FauxBureau {
        let mut b = FauxBureau::avec_appli();
        b.processus.push(p(50, 4, "explorer.exe", Some(1)));
        b.processus.push(p(60, 50, "KeePassXC.exe", Some(2)));
        b.fenetres.push(f(7, 60, "Base.kdbx - KeePassXC"));
        b
    }

    /// Ajoute au faux une fenêtre que W possède, d'un processus 300 hors de l'arbre de P : chaque
    /// arbre lu porte, après celui d'essai, une `Window` « Invite » (19 : parent 0, processus 300,
    /// une fenêtre), qui porte un `Edit` « Secret » (20 : id `secret`, qui offre Value) et un
    /// `Button` « OK » (21 : id `ok`, invocable), tous deux du processus 300 ; le processus 300, de
    /// parent 0, rejoint les processus du poste.
    pub(crate) fn possedee(b: &mut FauxBureau) {
        for a in &mut b.arbres {
            a.push(ElementLu {
                pid: 300,
                fenetre: true,
                ..e(Some(0), FENETRE, "Invite")
            });
            a.push(ElementLu {
                pid: 300,
                id: "secret".into(),
                lecture_seule: Some(false),
                ..e(Some(19), 50_004, "Secret")
            });
            a.push(ElementLu {
                pid: 300,
                id: "ok".into(),
                invocable: true,
                ..e(Some(19), 50_000, "OK")
            });
        }
        b.processus.push(p(300, 0, "invite.exe", Some(1)));
    }

    /// Vrai si chaque `Envoi` et chaque `Agir` suit exactement `[PremierPlan, Processus,
    /// PremierPlan]`, ou `[PremierPlan, Processus, PremierPlan, <lectures sans Processus ni
    /// PremierPlan>, PremierPlan]`, et s'il y en a au moins un : pour un geste sans activation ni
    /// insertion partielle, le premier plan déjà accepté. Les lectures d'entre-deux ne portent ni
    /// geste (`Restaurer`, `Demande`, `Envoi`, `Agir`), et il y en a au moins une qui n'est pas une
    /// attente : une attente seule, ou un geste, n'en tiennent pas lieu.
    pub(crate) fn premier_plan_juste_avant(b: &FauxBureau) -> bool {
        let unites: Vec<usize> = (0..b.appels.len())
            .filter(|&i| matches!(b.appels[i], AppelFaux::Envoi(_) | AppelFaux::Agir(..)))
            .collect();
        !unites.is_empty() && unites.iter().all(|&i| garde_avant(&b.appels[..i]))
    }

    /// Vrai si `avant` finit par la garde d'une unité : le premier plan accepté, puis, s'il y a
    /// des lectures d'entre-deux, une seule relecture du premier plan après elles.
    // Le segment d'entre-deux s'arrête au premier appel, en remontant, qui n'est pas une lecture
    // d'entre-deux : le premier plan, l'instantané ou un geste.
    fn garde_avant(avant: &[AppelFaux]) -> bool {
        const ACCEPTE: [AppelFaux; 3] = [
            AppelFaux::PremierPlan,
            AppelFaux::Processus,
            AppelFaux::PremierPlan,
        ];
        if avant.ends_with(&ACCEPTE) {
            return true;
        }
        let Some((AppelFaux::PremierPlan, reste)) = avant.split_last() else {
            return false;
        };
        let entre_deux: Vec<&AppelFaux> = reste
            .iter()
            .rev()
            .take_while(|a| {
                !matches!(
                    a,
                    AppelFaux::PremierPlan
                        | AppelFaux::Processus
                        | AppelFaux::Restaurer(_)
                        | AppelFaux::Demande(_)
                        | AppelFaux::Envoi(_)
                        | AppelFaux::Agir(..)
                )
            })
            .collect();
        entre_deux
            .iter()
            .any(|a| !matches!(a, AppelFaux::Attendre(_)))
            && reste[..reste.len() - entre_deux.len()].ends_with(&ACCEPTE)
    }

    #[test]
    fn premier_plan_juste_avant_par_cas() {
        use crate::domaine::bureau::GesteUia;
        use crate::domaine::fenetre::IdFenetre;
        let pp = AppelFaux::PremierPlan;
        let pr = AppelFaux::Processus;
        let envoi = AppelFaux::Envoi(Vec::new());
        let agir = AppelFaux::Agir(3, GesteUia::Invoquer);
        let lire = AppelFaux::LireFocus;
        let arbre = AppelFaux::LireArbre(IdFenetre(1));
        let avec = |appels: Vec<AppelFaux>| {
            let mut b = FauxBureau::avec_appli();
            b.appels = appels;
            premier_plan_juste_avant(&b)
        };
        assert!(avec(vec![
            pp.clone(),
            pr.clone(),
            pp.clone(),
            envoi.clone()
        ]));
        assert!(avec(vec![pp.clone(), pr.clone(), pp.clone(), agir.clone()]));
        assert!(avec(vec![
            pp.clone(),
            pr.clone(),
            pp.clone(),
            lire.clone(),
            arbre.clone(),
            pp.clone(),
            agir.clone(),
            pp.clone(),
            pr.clone(),
            pp.clone(),
            envoi.clone(),
        ]));
        // Aucune unité.
        assert!(!avec(vec![pp.clone(), pr.clone(), pp.clone()]));
        // Une lecture entre la garde et l'envoi.
        assert!(!avec(vec![
            pp.clone(),
            pr.clone(),
            pp.clone(),
            lire.clone(),
            envoi.clone(),
        ]));
        // Deux relectures, ou une relecture sans lecture d'entre-deux.
        assert!(!avec(vec![
            pp.clone(),
            pr.clone(),
            pp.clone(),
            lire.clone(),
            pp.clone(),
            pp.clone(),
            envoi.clone(),
        ]));
        assert!(!avec(vec![
            pp.clone(),
            pr.clone(),
            pp.clone(),
            pp.clone(),
            agir.clone(),
        ]));
        // Un instantané parmi les lectures d'entre-deux, ou une garde incomplète.
        assert!(!avec(vec![
            pp.clone(),
            pr.clone(),
            pp.clone(),
            lire.clone(),
            pr.clone(),
            pp.clone(),
            envoi.clone(),
        ]));
        assert!(!avec(vec![pr.clone(), pp.clone(), envoi.clone()]));
        // Un geste ou une attente n'est pas une lecture d'entre-deux : la seconde unité n'a alors
        // qu'une lecture du premier plan.
        let attente = AppelFaux::Attendre(crate::domaine::bureau::Duree(5));
        assert!(!avec(vec![
            pp.clone(),
            pr.clone(),
            pp.clone(),
            envoi.clone(),
            attente.clone(),
            pp.clone(),
            envoi.clone(),
        ]));
        assert!(!avec(vec![
            pp.clone(),
            pr.clone(),
            pp.clone(),
            agir.clone(),
            pp.clone(),
            agir.clone(),
        ]));
        assert!(!avec(vec![
            pp.clone(),
            pr.clone(),
            pp.clone(),
            attente.clone(),
            pp.clone(),
            envoi.clone(),
        ]));
        // Une attente parmi des lectures, comme la sonde d'un arbre vide, passe.
        assert!(avec(vec![
            pp.clone(),
            pr.clone(),
            pp.clone(),
            arbre.clone(),
            attente,
            arbre.clone(),
            lire.clone(),
            pp.clone(),
            envoi.clone(),
        ]));
        // La seconde unité sans sa garde.
        assert!(!avec(vec![
            pp.clone(),
            pr.clone(),
            pp.clone(),
            envoi.clone(),
            agir,
        ]));
        assert!(!avec(vec![envoi]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domaine::bureau::ErreurUia;
    use crate::domaine::bureau::FocusLu;
    use crate::domaine::bureau::WTS_DEVERROUILLE;
    use crate::domaine::bureau::WTS_INCONNU;
    use crate::domaine::cli::VERSION;
    use crate::domaine::cli::essai::cible;
    use crate::domaine::element::UIA_DELAI;
    use crate::domaine::element::essai::arbre_d_essai;
    use crate::domaine::element::essai::vide;
    use crate::domaine::faux::Accord;
    use crate::domaine::faux::AppelFaux;
    use crate::domaine::faux::FauxBureau;
    use crate::domaine::faux::Reduction;
    use crate::domaine::faux::TOUJOURS;
    use crate::domaine::fenetre::essai::f;
    use crate::domaine::fenetre::essai::p;
    use crate::domaine::fenetre::essai::pp;
    use crate::domaine::gestes::essai::appele;
    use crate::domaine::gestes::essai::aucun_geste;
    use crate::domaine::gestes::essai::avec_keepassxc_par_explorer;
    use crate::domaine::gestes::essai::compte;
    use crate::domaine::gestes::essai::ecoule;
    use crate::domaine::gestes::essai::gestes;
    use crate::domaine::gestes::essai::premier_plan_juste_avant;
    use crate::domaine::gestes::essai::x;
    use crate::domaine::lectures::DELAIS;
    use crate::domaine::touches::CRAN;
    use crate::domaine::touches::NomTouche;
    use crate::domaine::touches::essai::touches;
    use std::collections::VecDeque;
    use std::path::PathBuf;

    /// Le début de chaque ligne du journal du faux bureau : sa date, puis sa session.
    const TETE: &str = "2026-11-22T10:20:30\tsession-essai\t";

    /// Vrai si un lot envoyé porte un événement de touche.
    fn une_touche_envoyee(b: &FauxBureau) -> bool {
        b.envois()
            .iter()
            .flatten()
            .any(|e| matches!(e, Evenement::Touche { .. }))
    }

    /// L'événement d'une touche non étendue.
    fn t(vk: u8, scan: u8, relachee: bool) -> Evenement {
        Evenement::Touche {
            vk,
            scan,
            etendue: false,
            relachee,
        }
    }

    /// Le lot de l'activation : Alt gauche enfoncée, 0xE8 enfoncée puis relâchée, Alt relâchée.
    fn alt_entourant() -> Vec<Evenement> {
        vec![
            t(0xA4, 0x38, false),
            t(0xE8, 0, false),
            t(0xE8, 0, true),
            t(0xA4, 0x38, true),
        ]
    }

    /// Les appels reçus juste après l'envoi d'Alt entourant.
    fn apres_alt(b: &FauxBureau) -> Vec<AppelFaux> {
        let alt = AppelFaux::Envoi(alt_entourant());
        b.appels
            .iter()
            .skip_while(|a| **a != alt)
            .skip(1)
            .cloned()
            .collect()
    }

    /// Une session verrouillée par son bureau d'entrée.
    fn session_verrouillee() -> EtatSession {
        EtatSession {
            bureau_d_entree: Some("Winlogon".into()),
            drapeaux: Some(WTS_DEVERROUILLE),
            etat: Some(WTS_ACTIF),
        }
    }

    // L'ordre des gardes.

    #[test]
    fn lecture_n_active_rien() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(x(&mut b, "fenetres").code, Code::Fait);
        assert!(aucun_geste(&b));
        assert!(
            !b.appels
                .iter()
                .any(|a| matches!(a, AppelFaux::PrendreVerrou(_)))
        );
    }
    #[test]
    fn journal_inaccessible_refuse_avant_tout_geste() {
        let mut b = FauxBureau::avec_appli();
        b.journal_ferme = true;
        let i = x(&mut b, "touche --fenetre appli-essai Tab");
        assert_eq!(i.code, Code::Refus);
        assert_eq!(
            i.erreur.as_deref(),
            Some("journal inaccessible : ouvert dans une autre application ?")
        );
        assert!(
            !b.appels
                .iter()
                .any(|a| matches!(a, AppelFaux::Fenetres | AppelFaux::Processus))
        );
        assert!(aucun_geste(&b));
        assert_eq!(compte(&b, &AppelFaux::OuvrirJournal), 1);
        assert!(!appele(&b, |a| matches!(a, AppelFaux::Ajout(_))));
    }
    #[test]
    fn touche_interdite_avant_le_journal() {
        let mut b = FauxBureau::avec_appli();
        b.journal_ferme = true;
        let i = x(&mut b, "touche --fenetre appli-essai Alt+Tab");
        assert_eq!(i.code, Code::Refus);
        assert_eq!(i.erreur.as_deref(), Some("touche interdite : Alt+Tab"));
        assert!(aucun_geste(&b));
    }
    #[test]
    fn touche_interdite_a_sa_ligne() {
        let mut b = FauxBureau::avec_appli();
        let i = x(&mut b, "touche --fenetre appli-essai Alt+Tab");
        assert_eq!(i.code, Code::Refus);
        assert!(!appele(&b, |a| matches!(a, AppelFaux::Fenetres)));
        assert_eq!(b.journal, vec![format!("{TETE}touche\t\t1\t\n")]);
    }
    #[test]
    fn usage_avant_la_touche_interdite() {
        let mut b = FauxBureau::avec_appli();
        let i = x(&mut b, "touche --fenetre appli-essai Alt+Tab --bidule");
        assert_eq!(i.code, Code::Usage);
        let erreur = i.erreur.unwrap_or_default();
        assert!(erreur.starts_with("option inconnue : --bidule"), "{erreur}");
        assert!(aucun_geste(&b));
    }
    #[test]
    fn texte_trop_long_avant_le_journal() {
        let mut b = FauxBureau::avec_appli();
        b.journal_ferme = true;
        let i = x(
            &mut b,
            &format!("taper --fenetre appli-essai --texte {}", "x".repeat(10_001)),
        );
        assert_eq!(
            i,
            Issue::arret(Arret::Usage(
                "texte trop long : 10001 caractères, 10000 au plus".into()
            ))
        );
        assert!(!appele(&b, |a| matches!(
            a,
            AppelFaux::Fenetres | AppelFaux::PrendreVerrou(_)
        )));
        assert!(aucun_geste(&b));
    }
    #[test]
    fn taper_texte_de_10001_caracteres_sort_en_64() {
        let mut b = FauxBureau::avec_appli();
        let i = x(
            &mut b,
            &format!("taper --fenetre appli-essai --texte {}", "x".repeat(10_001)),
        );
        assert_eq!(
            i,
            Issue::arret(Arret::Usage(
                "texte trop long : 10001 caractères, 10000 au plus".into()
            ))
        );
        assert!(!appele(&b, |a| matches!(
            a,
            AppelFaux::Fenetres | AppelFaux::PrendreVerrou(_)
        )));
        assert!(aucun_geste(&b));
        assert_eq!(b.journal, vec![format!("{TETE}taper\t\t64\t\n")]);
    }
    #[test]
    fn taper_un_fichier_illisible_sort_en_64() {
        let mut b = FauxBureau::avec_appli();
        let i = x(&mut b, "taper --fenetre appli-essai --fichier f.txt");
        assert_eq!(
            i,
            Issue::arret(Arret::Usage("fichier illisible : f.txt".into()))
        );
        assert!(appele(&b, |a| *a == AppelFaux::LireFichier(40_007)));
        assert!(!appele(&b, |a| matches!(a, AppelFaux::Fenetres)));
        assert!(aucun_geste(&b));
    }
    #[test]
    fn taper_une_entree_illisible_sort_en_64() {
        let mut b = FauxBureau::avec_appli();
        b.entree = None;
        let i = x(&mut b, "taper --fenetre appli-essai -");
        assert_eq!(
            i,
            Issue::arret(Arret::Usage("entrée standard illisible".into()))
        );
        assert!(appele(&b, |a| *a == AppelFaux::LireEntree(40_007)));
        assert!(!appele(&b, |a| matches!(a, AppelFaux::Fenetres)));
        assert!(aucun_geste(&b));
    }
    /// `taper --fenetre appli-essai`, puis `source`, des arguments passés tels quels : un texte peut
    /// porter une espace, un caractère de contrôle, ou être vide.
    fn taper_avec(source: &[&str]) -> Vec<OsString> {
        ["pilote", "taper", "--fenetre", "appli-essai"]
            .iter()
            .chain(source)
            .map(OsString::from)
            .collect()
    }
    /// Vrai si l'analyse a refusé avant le journal et toute lecture de fenêtre : la seule ligne du
    /// journal est celle de `taper` au code 64, et rien n'est lu ni fait du poste.
    fn refuse_a_l_analyse(b: &FauxBureau) -> bool {
        aucun_geste(b)
            && !appele(b, |a| {
                matches!(a, AppelFaux::Fenetres | AppelFaux::PrendreVerrou(_))
            })
            && b.journal == vec![format!("{TETE}taper\t\t64\t\n")]
    }
    // Un caractère de contrôle autre que la tabulation, CR et LF refuse en 64 à l'analyse, quelle
    // que soit la source du texte : `--texte`, un fichier, l'entrée standard.
    #[test]
    fn caractere_de_controle_refuse_pour_chaque_source() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            executer(&taper_avec(&["--texte", "a\u{1b}b"]), &mut b),
            Issue::arret(Arret::Usage("caractère de contrôle : U+001B".into()))
        );
        assert!(refuse_a_l_analyse(&b));
        let mut b = FauxBureau::avec_appli();
        b.fichiers = vec![(PathBuf::from("c.txt"), b"a\x08b\r\n".to_vec())];
        assert_eq!(
            x(&mut b, "taper --fenetre appli-essai --fichier c.txt"),
            Issue::arret(Arret::Usage("caractère de contrôle : U+0008".into()))
        );
        assert!(refuse_a_l_analyse(&b));
        let mut b = FauxBureau::avec_appli();
        b.entree = Some("a\u{85}b".as_bytes().to_vec());
        assert_eq!(
            x(&mut b, "taper --fenetre appli-essai -"),
            Issue::arret(Arret::Usage("caractère de contrôle : U+0085".into()))
        );
        assert!(refuse_a_l_analyse(&b));
        // Avant le journal : un journal fermé ne change ni le code ni le message.
        let mut b = FauxBureau::avec_appli();
        b.journal_ferme = true;
        b.entree = Some(b"\x7f".to_vec());
        assert_eq!(
            x(&mut b, "taper --fenetre appli-essai -"),
            Issue::arret(Arret::Usage("caractère de contrôle : U+007F".into()))
        );
        assert!(aucun_geste(&b));
    }
    // Un fichier ASCII en UTF-16LE sans BOM, ses NUL compris, est illisible.
    #[test]
    fn utf16_sans_bom_refuse_comme_illisible() {
        let mut b = FauxBureau::avec_appli();
        b.fichiers = vec![(
            PathBuf::from("u.txt"),
            vec![b'a', 0, b'b', 0, b'\r', 0, b'\n', 0],
        )];
        assert_eq!(
            x(&mut b, "taper --fenetre appli-essai --fichier u.txt"),
            Issue::arret(Arret::Usage(
                "texte illisible : ni UTF-8 ni UTF-16 à BOM".into()
            ))
        );
        assert!(refuse_a_l_analyse(&b));
    }
    // Un texte vide refuse en 64 à l'analyse, pour chaque source : `--texte ""`, un fichier qui ne
    // porte qu'un saut de ligne, une entrée standard vide. Rien n'est activé.
    #[test]
    fn texte_vide_refuse_pour_chaque_source() {
        let vide = Issue::arret(Arret::Usage("texte vide".into()));
        let mut b = FauxBureau::avec_appli();
        assert_eq!(executer(&taper_avec(&["--texte", ""]), &mut b), vide);
        assert!(refuse_a_l_analyse(&b));
        let mut b = FauxBureau::avec_appli();
        b.fichiers = vec![(PathBuf::from("v.txt"), b"\r\n".to_vec())];
        assert_eq!(
            x(&mut b, "taper --fenetre appli-essai --fichier v.txt"),
            vide
        );
        assert!(refuse_a_l_analyse(&b));
        let mut b = FauxBureau::avec_appli();
        b.entree = Some(Vec::new());
        assert_eq!(x(&mut b, "taper --fenetre appli-essai -"), vide);
        assert!(refuse_a_l_analyse(&b));
    }
    // Un fichier ou une entrée standard se lisent au plus 40 007 octets : au-delà de 40 006, le texte
    // dépasse forcément 10 000 caractères, et refuse en 64 à l'analyse. À 40 006 octets, il passe la
    // borne des octets et se juge en caractères.
    #[test]
    fn lecture_bornee_en_octets_refuse_en_64() {
        let trop = Issue::arret(Arret::Usage(
            "texte trop long : plus de 40006 octets, 10000 caractères au plus".into(),
        ));
        let mut b = FauxBureau::avec_appli();
        b.fichiers = vec![(PathBuf::from("g.txt"), vec![b'x'; 50_000])];
        assert_eq!(
            x(&mut b, "taper --fenetre appli-essai --fichier g.txt"),
            trop
        );
        assert!(appele(&b, |a| *a == AppelFaux::LireFichier(40_007)));
        assert!(refuse_a_l_analyse(&b));
        let mut b = FauxBureau::avec_appli();
        b.entree = Some(vec![b'y'; 40_007]);
        assert_eq!(x(&mut b, "taper --fenetre appli-essai -"), trop);
        assert!(appele(&b, |a| *a == AppelFaux::LireEntree(40_007)));
        assert!(refuse_a_l_analyse(&b));
        let mut b = FauxBureau::avec_appli();
        b.fichiers = vec![(PathBuf::from("b.txt"), vec![b'x'; 40_006])];
        assert_eq!(
            x(&mut b, "taper --fenetre appli-essai --fichier b.txt"),
            Issue::arret(Arret::Usage(
                "texte trop long : 40006 caractères, 10000 au plus".into()
            ))
        );
        assert!(refuse_a_l_analyse(&b));
    }
    // Les touches interdites se jugent sur tous les arguments avant qu'aucun nom ne s'analyse : une
    // touche inconnue placée avant une interdite ne change ni le code ni le message.
    #[test]
    fn interdite_avant_l_inconnue_d_un_autre_argument() {
        for s in [
            "touche --fenetre appli-essai Bidule Alt+Tab",
            "touche --fenetre appli-essai Tab Bidule Win+R",
            "touche --fenetre appli-essai F13 Alt+F6",
        ] {
            let mut b = FauxBureau::avec_appli();
            let interdite = s.rsplit(' ').next().unwrap_or_default();
            assert_eq!(
                x(&mut b, s),
                Issue::arret(Arret::Refus(format!("touche interdite : {interdite}"))),
                "{s}"
            );
            assert!(aucun_geste(&b), "{s}");
        }
    }
    // Ctrl+F6 se juge avec les autres interdites, avant le nom inconnu qui la précède, et la
    // commande ne lit aucune fenêtre.
    #[test]
    fn ctrl_f6_avant_l_inconnu() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai Bidule Ctrl+F6"),
            Issue::arret(Arret::Refus("touche interdite : Ctrl+F6".into()))
        );
        assert!(!appele(&b, |a| matches!(a, AppelFaux::Fenetres)));
    }
    #[test]
    fn fenetre_refusee_avant_le_verrou() {
        let mut b = FauxBureau::avec_appli();
        b.processus.push(p(7, 4, "SystemSettings.exe", Some(1)));
        b.fenetres.push(f(2, 7, "Paramètres"));
        let i = x(&mut b, "touche --fenetre SystemSettings Tab");
        assert_eq!(
            i,
            Issue::arret(Arret::Refus(
                "fenêtre refusée : processus SystemSettings".into()
            ))
        );
        assert!(!appele(&b, |a| matches!(a, AppelFaux::PrendreVerrou(_))));
        assert!(aucun_geste(&b));
    }
    // KeePassXC : la règle du champ (ADR-0005, « KeePassXC »).

    /// Le focus de KeePassXC (60) dans le champ de mot de passe de l'arbre d'essai (5).
    fn focus_mdp() -> Result<Option<FocusLu>, ErreurUia> {
        Ok(Some(FocusLu {
            pid: 60,
            motdepasse: true,
            indice: Some(5),
        }))
    }

    /// Le focus de KeePassXC (60) dans le champ ordinaire de l'arbre d'essai (4).
    fn focus_libre() -> Result<Option<FocusLu>, ErreurUia> {
        Ok(Some(FocusLu {
            pid: 60,
            motdepasse: false,
            indice: Some(4),
        }))
    }

    /// Le poste de `avec_keepassxc_par_explorer`, sa fenêtre 7 au premier plan, pour que les unités
    /// partent sans activation, et ces focus lus dans l'ordre.
    fn keepassxc(focus: Vec<Result<Option<FocusLu>, ErreurUia>>) -> FauxBureau {
        let mut b = avec_keepassxc_par_explorer();
        b.premier_plan = Some(pp(7, 60, Vec::new()));
        b.focus = VecDeque::from(focus);
        b
    }

    /// Le poste d'essai, dont la fenêtre 1 porte une fenêtre enfant de KeePassXC (300).
    fn appli_avec_un_enfant_keepassxc() -> FauxBureau {
        let mut b = FauxBureau::avec_appli();
        b.processus.push(p(300, 4, "KeePassXC.exe", Some(1)));
        b.fenetres[0].pids_enfants = vec![300];
        b
    }

    /// `executer` sur ces arguments, `pilote` en tête : pour un texte qui porte une tabulation ou
    /// un saut de ligne, que `x` couperait.
    fn xa(b: &mut FauxBureau, args: &[&str]) -> Issue {
        let mut tous = vec![OsString::from("pilote")];
        tous.extend(args.iter().map(OsString::from));
        let issue = executer(&tous, b);
        assert!(!b.ordre_rompu);
        issue
    }

    fn refus(m: &str) -> Issue {
        Issue::arret(Arret::Refus(m.into()))
    }

    /// Les appels de l'automatisation, dans l'ordre.
    fn appels_uia(b: &FauxBureau) -> Vec<AppelFaux> {
        b.appels
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    AppelFaux::OuvrirUia(_)
                        | AppelFaux::LireArbre(_)
                        | AppelFaux::LireFocus
                        | AppelFaux::Repond(..)
                )
            })
            .cloned()
            .collect()
    }

    const TEXTE_REFUSE: &str =
        "KeePassXC : un texte qui porte une tabulation ou un saut de ligne est refusé";

    #[test]
    fn keepassxc_taper_passe_hors_d_un_champ_de_mot_de_passe() {
        let mut b = keepassxc(vec![focus_libre()]);
        let i = x(&mut b, "taper --fenetre explorer --texte ab");
        assert_eq!(i, Issue::fait(vec![]));
        assert_eq!(b.envois().len(), 2);
        assert_eq!(
            appels_uia(&b),
            vec![
                AppelFaux::Repond(IdFenetre(7), Duree(2_000)),
                AppelFaux::OuvrirUia(DELAIS),
                AppelFaux::LireArbre(IdFenetre(7)),
                AppelFaux::LireFocus,
                AppelFaux::LireFocus,
            ]
        );
        // L'élément 1, une fenêtre de P (KeePassXC), qu'`admis` admet sans juger son nom : le focus
        // 4, sous lui, reste accepté.
        let mut b = keepassxc(vec![focus_libre()]);
        let mut a = arbre_d_essai();
        a[1].fenetre = true;
        a[1].pid = 60;
        b.arbres = VecDeque::from([a]);
        let i = x(&mut b, "taper --fenetre explorer --texte ab");
        assert_eq!(i, Issue::fait(vec![]));
        assert_eq!(b.envois().len(), 2);
    }

    #[test]
    fn keepassxc_refuse_taper_dans_un_champ_de_mot_de_passe() {
        let mut b = keepassxc(vec![focus_mdp()]);
        let i = x(&mut b, "taper --fenetre explorer --texte ab");
        assert_eq!(
            i,
            refus("KeePassXC : focus dans un champ de mot de passe ; 0 unités sur 2 sont parties")
        );
        assert!(b.envois().is_empty());
        // Le journal nomme le processus de la fenêtre retenue, P, non le nom demandé.
        assert_eq!(b.journal, vec![format!("{TETE}taper\tKeePassXC\t1\t2\n")]);
    }

    // Le champ se juge sur le marquage du focus lu comme sur celui de l'arbre : un champ marqué
    // dans l'arbre refuse, même si le focus lu ne le dit pas.
    #[test]
    fn keepassxc_juge_aussi_le_marquage_de_l_arbre() {
        let mut b = keepassxc(vec![Ok(Some(FocusLu {
            pid: 60,
            motdepasse: false,
            indice: Some(5),
        }))]);
        let i = x(&mut b, "taper --fenetre explorer --texte ab");
        assert_eq!(
            i,
            refus("KeePassXC : focus dans un champ de mot de passe ; 0 unités sur 2 sont parties")
        );
        assert!(b.envois().is_empty());
    }

    #[test]
    fn keepassxc_ouverture_et_arbre_rates_sortent_en_3() {
        let echoue = |m: &str| Issue::arret(Arret::Echec(format!("échec du système : {m}")));
        let mut b = keepassxc(vec![focus_libre()]);
        b.repond = false;
        let i = x(&mut b, "taper --fenetre explorer --texte ab");
        assert_eq!(i, echoue("la fenêtre ne répond pas"));
        assert!(appele(&b, |a| matches!(a, AppelFaux::Repond(..))));
        assert!(!appele(&b, |a| matches!(a, AppelFaux::OuvrirUia(_))));
        assert!(b.envois().is_empty());
        let mut b = keepassxc(vec![focus_libre()]);
        b.erreur_ouverture = Some(ErreurUia {
            code: UIA_DELAI,
            texte: "ouverture".into(),
        });
        let i = x(&mut b, "taper --fenetre explorer --texte ab");
        assert_eq!(i, echoue("délai de l'automatisation dépassé"));
        assert!(b.envois().is_empty());
        let mut b = keepassxc(vec![focus_libre()]);
        b.erreur_arbre = Some(ErreurUia {
            code: UIA_DELAI,
            texte: "arbre".into(),
        });
        let i = x(&mut b, "touche --fenetre explorer Tab");
        assert_eq!(i, echoue("délai de l'automatisation dépassé"));
        assert!(b.envois().is_empty());
        assert!(!appele(&b, |a| matches!(a, AppelFaux::LireFocus)));
    }

    #[test]
    fn keepassxc_relit_le_focus_avant_chaque_unite() {
        let mut b = keepassxc(vec![focus_libre(), focus_mdp()]);
        let i = x(&mut b, "taper --fenetre explorer --texte abc");
        assert_eq!(
            i,
            refus("KeePassXC : focus dans un champ de mot de passe ; 1 unités sur 3 sont parties")
        );
        assert_eq!(b.envois().len(), 1);
        assert_eq!(compte(&b, &AppelFaux::LireFocus), 2);
        // L'arbre ne se relit pas tant que la fenêtre au premier plan ne change pas.
        assert_eq!(compte(&b, &AppelFaux::LireArbre(IdFenetre(7))), 1);
    }

    // L'arbre se relit quand la fenêtre au premier plan change entre deux unités : un dialogue que
    // W possède prend le premier plan après la première.
    #[test]
    fn keepassxc_relit_l_arbre_quand_le_premier_plan_change() {
        let mut b = appli_avec_un_enfant_keepassxc();
        b.focus = VecDeque::from([focus_libre()]);
        b.vol = Some((1, pp(2, 100, vec![IdFenetre(1)])));
        let i = x(&mut b, "taper --fenetre appli-essai --texte ab");
        assert_eq!(i, Issue::fait(vec![]));
        assert_eq!(compte(&b, &AppelFaux::LireArbre(IdFenetre(1))), 1);
        assert_eq!(compte(&b, &AppelFaux::LireArbre(IdFenetre(2))), 1);
    }

    // Un arbre qui reste vide se sonde 2 s, puis le focus, qui n'est pas dans cet arbre, est
    // illisible.
    #[test]
    fn keepassxc_sonde_l_arbre_vide_2_s() {
        let mut b = keepassxc(vec![focus_libre()]);
        b.arbres = VecDeque::from([vide()]);
        let i = x(&mut b, "touche --fenetre explorer Tab");
        assert_eq!(
            i,
            refus("KeePassXC : focus illisible ; 0 unités sur 1 sont parties")
        );
        assert_eq!(ecoule(&b), 2_000);
        assert_eq!(compte(&b, &AppelFaux::LireArbre(IdFenetre(7))), 21);
    }

    // Un enfant KeePassXC vu à la retenue garde la règle, même absent de W relue.
    #[test]
    fn keepassxc_vu_a_la_retenue_garde_la_regle() {
        let mut b = appli_avec_un_enfant_keepassxc();
        b.relecture = Some(vec![f(1, 100, "Appli d'essai")]);
        b.focus = VecDeque::from([focus_mdp()]);
        let i = x(&mut b, "taper --fenetre appli-essai --texte a");
        assert_eq!(
            i,
            refus("KeePassXC : focus dans un champ de mot de passe ; 0 unités sur 1 sont parties")
        );
        assert!(b.envois().is_empty());
    }

    #[test]
    fn keepassxc_sonde_l_arbre_avant_le_focus() {
        let mut b = keepassxc(vec![focus_libre()]);
        b.arbres = VecDeque::from([vide(), arbre_d_essai()]);
        let i = x(&mut b, "touche --fenetre explorer Tab");
        assert_eq!(i, Issue::fait(vec![]));
        assert_eq!(
            appels_uia(&b)[2..],
            [
                AppelFaux::LireArbre(IdFenetre(7)),
                AppelFaux::LireArbre(IdFenetre(7)),
                AppelFaux::LireFocus,
            ]
        );
        assert!(ecoule(&b) >= 100);
    }

    // Un premier plan relu, même accepté, doit égaler celui d'avant les lectures d'entre-deux.
    #[test]
    fn keepassxc_premier_plan_change_pendant_la_lecture_du_focus() {
        let mut b = appli_avec_un_enfant_keepassxc();
        b.focus = VecDeque::from([focus_libre()]);
        b.vol_apres_le_focus = Some((1, pp(2, 100, vec![IdFenetre(1)])));
        let i = x(&mut b, "taper --fenetre appli-essai --texte ab");
        assert_eq!(
            i,
            refus("le premier plan a changé : 0 unités sur 2 sont parties")
        );
        assert!(b.envois().is_empty());
    }

    #[test]
    fn keepassxc_refuse_un_texte_qui_porte_une_tabulation() {
        for t in ["a\tb", "a\nb", "a\r\nb", "a\rb"] {
            let mut b = keepassxc(vec![focus_libre()]);
            let i = xa(&mut b, &["taper", "--fenetre", "explorer", "--texte", t]);
            assert_eq!(i, refus(TEXTE_REFUSE), "{t:?}");
            assert!(!appele(&b, |a| matches!(a, AppelFaux::PrendreVerrou(_))));
            assert!(aucun_geste(&b));
            // Hors de KeePassXC, le même texte part.
            let mut b = FauxBureau::avec_appli();
            let i = xa(&mut b, &["taper", "--fenetre", "appli-essai", "--texte", t]);
            assert_eq!(i, Issue::fait(vec![]), "{t:?}");
        }
        // La règle vaut pour `taper` seul : `touche Tab` part hors d'un champ de mot de passe.
        let mut b = keepassxc(vec![focus_libre()]);
        assert_eq!(
            x(&mut b, "touche --fenetre explorer Tab"),
            Issue::fait(vec![])
        );
    }

    #[test]
    fn keepassxc_touche_dans_un_champ_de_mot_de_passe() {
        for t in [
            "Tab", "Maj+Tab", "Haut", "Bas", "Gauche", "Droite", "Debut", "Fin", "PageHaut",
            "PageBas", "Echap",
        ] {
            let mut b = keepassxc(vec![focus_mdp()]);
            let i = x(&mut b, &format!("touche --fenetre explorer {t}"));
            assert_eq!(i, Issue::fait(vec![]), "{t}");
            assert_eq!(b.envois().len(), 1, "{t}");
        }
        for t in [
            "Entree",
            "Espace",
            "Ctrl+V",
            "Ctrl+Tab",
            "Maj+Haut",
            "Alt+Bas",
            "F2",
            "Maj+Echap",
            "Ctrl+Fin",
        ] {
            let mut b = keepassxc(vec![focus_mdp()]);
            let i = x(&mut b, &format!("touche --fenetre explorer {t}"));
            assert_eq!(
                i,
                refus(
                    "KeePassXC : seules les touches de déplacement passent dans un champ de mot \
                     de passe ; 0 unités sur 1 sont parties"
                ),
                "{t}"
            );
            assert!(b.envois().is_empty(), "{t}");
            // Hors d'un champ de mot de passe, la même touche part.
            let mut b = keepassxc(vec![focus_libre()]);
            let i = x(&mut b, &format!("touche --fenetre explorer {t}"));
            assert_eq!(i, Issue::fait(vec![]), "{t}");
        }
        // Chaque unité se juge sur sa combinaison, `--fois` compris : Tab, Entree (libre), Tab
        // (champ), puis Entree dans le champ refuse.
        let mut b = keepassxc(vec![focus_libre(), focus_libre(), focus_mdp()]);
        let i = x(&mut b, "touche --fenetre explorer Tab Entree --fois 2");
        assert_eq!(
            i,
            refus(
                "KeePassXC : seules les touches de déplacement passent dans un champ de mot de \
                 passe ; 3 unités sur 4 sont parties"
            )
        );
        assert_eq!(b.envois().len(), 3);
    }

    #[test]
    fn keepassxc_focus_illisible_refuse() {
        let lu = |indice: Option<usize>| {
            Ok(Some(FocusLu {
                pid: 60,
                motdepasse: false,
                indice,
            }))
        };
        let cas: Vec<Result<Option<FocusLu>, ErreurUia>> = vec![
            Ok(None),
            Err(ErreurUia {
                code: 0x8000_4005,
                texte: "focus".into(),
            }),
            lu(None),
            lu(Some(0)),
            lu(Some(1)),
            lu(Some(2)),
            lu(Some(99)),
        ];
        for focus in cas {
            let mut b = keepassxc(vec![focus.clone()]);
            let i = x(&mut b, "touche --fenetre explorer Tab");
            assert_eq!(
                i,
                refus("KeePassXC : focus illisible ; 0 unités sur 1 sont parties"),
                "{focus:?}"
            );
            assert!(b.envois().is_empty(), "{focus:?}");
        }
        // Une fenêtre de P, admise, hors de l'indice 0 : son type `Window` la rend illisible.
        let mut b = keepassxc(vec![lu(Some(19))]);
        let mut a = arbre_d_essai();
        a.push(ElementLu {
            fenetre: true,
            pid: 60,
            ..crate::domaine::element::essai::e(
                Some(2),
                crate::domaine::element::FENETRE,
                "Dialogue",
            )
        });
        b.arbres = VecDeque::from([a]);
        let i = x(&mut b, "touche --fenetre explorer Tab");
        assert_eq!(
            i,
            refus("KeePassXC : focus illisible ; 0 unités sur 1 sont parties")
        );
        // La fenêtre lue elle-même, quel que soit son type.
        let mut b = keepassxc(vec![lu(Some(0))]);
        let mut a = arbre_d_essai();
        a[0].genre = 50_000;
        b.arbres = VecDeque::from([a]);
        let i = x(&mut b, "touche --fenetre explorer Tab");
        assert_eq!(
            i,
            refus("KeePassXC : focus illisible ; 0 unités sur 1 sont parties")
        );
        // L'élément 4, une fenêtre d'un processus 300 que `borner` écarte.
        let mut b = keepassxc(vec![focus_libre()]);
        let mut a = arbre_d_essai();
        a[4].fenetre = true;
        a[4].pid = 300;
        b.arbres = VecDeque::from([a]);
        let i = x(&mut b, "touche --fenetre explorer Tab");
        assert_eq!(
            i,
            refus("KeePassXC : focus illisible ; 0 unités sur 1 sont parties")
        );
        assert!(b.envois().is_empty());
    }

    #[test]
    fn keepassxc_attend_100_ms_entre_deux_unites() {
        let mut b = keepassxc(vec![focus_libre()]);
        assert_eq!(
            x(&mut b, "taper --fenetre explorer --texte ab"),
            Issue::fait(vec![])
        );
        assert_eq!(compte(&b, &AppelFaux::Attendre(Duree(100))), 2);
        assert_eq!(compte(&b, &AppelFaux::Attendre(CADENCE)), 0);
        let envois: Vec<usize> = (0..b.appels.len())
            .filter(|&i| matches!(b.appels[i], AppelFaux::Envoi(_)))
            .collect();
        for &i in &envois {
            assert_eq!(b.appels[i + 1], AppelFaux::Attendre(Duree(100)));
        }
    }

    #[test]
    fn keepassxc_enfant_de_w_applique_la_regle() {
        let mut b = appli_avec_un_enfant_keepassxc();
        b.focus = VecDeque::from([focus_mdp()]);
        let i = x(&mut b, "taper --fenetre appli-essai --texte a");
        assert_eq!(
            i,
            refus("KeePassXC : focus dans un champ de mot de passe ; 0 unités sur 1 sont parties")
        );
        assert!(appele(&b, |a| *a == AppelFaux::LireArbre(IdFenetre(1))));
        assert!(b.envois().is_empty());
        // `activer` ne lit pas le focus, ni n'ouvre l'automatisation.
        let mut b = appli_avec_un_enfant_keepassxc();
        b.focus = VecDeque::from([focus_mdp()]);
        assert_eq!(x(&mut b, "activer --fenetre appli-essai").code, Code::Fait);
        assert!(appels_uia(&b).is_empty());
    }

    // L'enfant KeePassXC ne paraît qu'à la relecture, après l'activation : la règle se rejuge.
    #[test]
    fn keepassxc_rejuge_apres_l_activation() {
        let mut b = FauxBureau::avec_appli();
        b.reduction = Reduction::JusquARestaurer;
        b.enfant_tardif = Some(p(300, 4, "KeePassXC.exe", Some(1)));
        let i = xa(
            &mut b,
            &["taper", "--fenetre", "appli-essai", "--texte", "a\tb"],
        );
        assert_eq!(i, refus(TEXTE_REFUSE));
        assert!(appele(&b, |a| matches!(a, AppelFaux::Restaurer(_))));
        assert!(!une_touche_envoyee(&b));
        let mut b = FauxBureau::avec_appli();
        b.reduction = Reduction::JusquARestaurer;
        b.enfant_tardif = Some(p(300, 4, "KeePassXC.exe", Some(1)));
        let i = x(&mut b, "taper --fenetre appli-essai --texte a");
        assert_eq!(i, Issue::fait(vec![]));
        let focus = b.appels.iter().position(|a| *a == AppelFaux::LireFocus);
        let envoi = b
            .appels
            .iter()
            .position(|a| matches!(a, AppelFaux::Envoi(_)));
        assert!(focus.is_some() && focus < envoi, "{:?}", b.appels);
        assert_eq!(b.envois().len(), 1);
    }

    #[test]
    fn hors_de_keepassxc_le_focus_ne_se_lit_pas() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "taper --fenetre appli-essai --texte ab"),
            Issue::fait(vec![])
        );
        assert!(appels_uia(&b).is_empty());
        assert_eq!(compte(&b, &AppelFaux::Attendre(CADENCE)), 2);
    }

    // Le niveau d'un dialogue que W possède, d'un autre processus (ADR-0005, « Le niveau
    // d'intégrité se juge par comparaison ») : jugé avant sa première unité, une fois.
    #[test]
    fn niveau_juge_pour_un_dialogue_d_un_autre_processus() {
        let dialogue = |niveau: Option<u32>| {
            let mut b = FauxBureau::avec_appli();
            b.processus.push(p(101, 100, "fils.exe", Some(6)));
            b.premier_plan = Some(pp(2, 101, vec![IdFenetre(1)]));
            b.niveaux = vec![(101, niveau)];
            b
        };
        let mut b = dialogue(Some(0x3000));
        let i = x(&mut b, "touche --fenetre appli-essai Tab");
        assert_eq!(i, refus("fenêtre plus élevée que pilote"));
        assert!(b.envois().is_empty());
        let mut b = dialogue(None);
        let i = x(&mut b, "touche --fenetre appli-essai Tab");
        assert_eq!(i, refus("niveau d'intégrité illisible"));
        assert!(b.envois().is_empty());
        let mut b = dialogue(Some(0x2000));
        let i = x(&mut b, "touche --fenetre appli-essai Tab --fois 3");
        assert_eq!(i, Issue::fait(vec![]));
        assert_eq!(b.envois().len(), 3);
        assert_eq!(compte(&b, &AppelFaux::Niveau(Some(101))), 1);
        assert_eq!(compte(&b, &AppelFaux::Niveau(Some(100))), 1);
        // Le niveau de `pilote` se relit avec celui du dialogue, pour le comparer.
        let mut b = dialogue(Some(0x2000));
        b.niveau_pilote = None;
        let i = x(&mut b, "touche --fenetre appli-essai Tab");
        assert_eq!(i, refus("niveau d'intégrité illisible"));
    }

    #[test]
    fn premier_plan_juste_avant_chaque_envoi_du_clavier() {
        let mut b = keepassxc(vec![focus_libre()]);
        assert_eq!(
            x(&mut b, "taper --fenetre explorer --texte ab"),
            Issue::fait(vec![])
        );
        assert!(premier_plan_juste_avant(&b), "{:?}", b.appels);
        assert_eq!(b.envois().len(), 2);
        focus_juste_avant(&b);
        let mut b = keepassxc(vec![focus_mdp()]);
        assert_eq!(
            x(&mut b, "touche --fenetre explorer Tab"),
            Issue::fait(vec![])
        );
        assert!(premier_plan_juste_avant(&b), "{:?}", b.appels);
        focus_juste_avant(&b);
        let mut b = FauxBureau::avec_appli();
        b.processus.push(p(101, 100, "fils.exe", Some(6)));
        b.premier_plan = Some(pp(2, 101, vec![IdFenetre(1)]));
        b.niveaux = vec![(101, Some(0x2000))];
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai Tab --fois 3"),
            Issue::fait(vec![])
        );
        assert!(premier_plan_juste_avant(&b), "{:?}", b.appels);
    }

    /// Pour KeePassXC : avant chaque envoi, le focus lu, puis une seule lecture du premier plan,
    /// puis l'envoi, sans instantané des processus entre eux.
    fn focus_juste_avant(b: &FauxBureau) {
        for i in (0..b.appels.len()).filter(|&i| matches!(b.appels[i], AppelFaux::Envoi(_))) {
            let avant = &b.appels[..i];
            let focus = avant
                .iter()
                .rposition(|a| *a == AppelFaux::LireFocus)
                .expect("un focus lu avant l'envoi");
            assert_eq!(
                avant[focus + 1..],
                [AppelFaux::PremierPlan],
                "{:?}",
                b.appels
            );
        }
    }

    // La garde d'une unité, avec des lectures propres au geste (`entre`), comme le pointeur les
    // fera : elles se lisent après le premier plan accepté, le niveau du PID qu'elles rendent se
    // juge une fois, puis une seule relecture du premier plan, égale.
    #[test]
    fn garde_lit_entre_deux_puis_relit_le_premier_plan() {
        let garde = |b: &mut FauxBureau| {
            b.processus.push(p(101, 100, "fils.exe", Some(6)));
            let r = retenir(&cible("appli-essai"), &b.fenetres, &b.processus).unwrap();
            Garde {
                r,
                juges: BTreeSet::from([100]),
                keepassxc: false,
                arbre_de: None,
                arbre: Vec::new(),
            }
        };
        let sous = |pid: u32| {
            move |pp: &PremierPlan, _: &[Processus], b: &mut dyn Bureau| -> Result<u32, Arret> {
                b.zone_cliente(pp.id);
                Ok(pid)
            }
        };
        let mut b = FauxBureau::avec_appli();
        let mut g = garde(&mut b);
        b.niveaux = vec![(101, Some(0x2000))];
        assert_eq!(
            garder_l_unite(&mut g, &mut b, Some(&mut sous(101))),
            Ok(Avant::Part { motdepasse: false })
        );
        assert_eq!(
            b.appels,
            vec![
                AppelFaux::PremierPlan,
                AppelFaux::Processus,
                AppelFaux::PremierPlan,
                AppelFaux::ZoneCliente(IdFenetre(1)),
                AppelFaux::Niveau(Some(101)),
                AppelFaux::Niveau(None),
                AppelFaux::PremierPlan,
            ]
        );
        assert!(g.juges.contains(&101));
        // Le PID déjà jugé ne se relit pas ; la relecture du premier plan suit `entre` quand même.
        b.appels.clear();
        assert_eq!(
            garder_l_unite(&mut g, &mut b, Some(&mut sous(101))),
            Ok(Avant::Part { motdepasse: false })
        );
        assert_eq!(
            b.appels,
            vec![
                AppelFaux::PremierPlan,
                AppelFaux::Processus,
                AppelFaux::PremierPlan,
                AppelFaux::ZoneCliente(IdFenetre(1)),
                AppelFaux::PremierPlan,
            ]
        );
        // Sans `entre` ni rien à juger : la seule lecture de la tranche 1.
        b.appels.clear();
        assert_eq!(
            garder_l_unite(&mut g, &mut b, None),
            Ok(Avant::Part { motdepasse: false })
        );
        assert_eq!(
            b.appels,
            vec![
                AppelFaux::PremierPlan,
                AppelFaux::Processus,
                AppelFaux::PremierPlan
            ]
        );
        // Un niveau plus haut sous le point refuse, avant toute relecture.
        let mut b = FauxBureau::avec_appli();
        let mut g = garde(&mut b);
        b.niveaux = vec![(101, Some(0x3000))];
        assert_eq!(
            garder_l_unite(&mut g, &mut b, Some(&mut sous(101))),
            Err(Arret::Refus("fenêtre plus élevée que pilote".into()))
        );
        assert_eq!(b.appels.last(), Some(&AppelFaux::Niveau(None)));
        // Un arrêt d'`entre` sort tel quel, sans relecture.
        let mut b = FauxBureau::avec_appli();
        let mut g = garde(&mut b);
        let mut rate =
            |_: &PremierPlan, _: &[Processus], _: &mut dyn Bureau| -> Result<u32, Arret> {
                Err(Arret::Refus("point recouvert par une autre fenêtre".into()))
            };
        assert_eq!(
            garder_l_unite(&mut g, &mut b, Some(&mut rate)),
            Err(Arret::Refus("point recouvert par une autre fenêtre".into()))
        );
        assert_eq!(
            b.appels,
            vec![
                AppelFaux::PremierPlan,
                AppelFaux::Processus,
                AppelFaux::PremierPlan
            ]
        );
        // Un premier plan qui n'est pas accepté : `Change`, sans rien lire d'autre.
        let mut b = FauxBureau::avec_appli();
        let mut g = garde(&mut b);
        b.premier_plan = Some(pp(50, 555, Vec::new()));
        assert_eq!(
            garder_l_unite(&mut g, &mut b, Some(&mut sous(101))),
            Ok(Avant::Change)
        );
        assert!(!appele(&b, |a| matches!(a, AppelFaux::ZoneCliente(_))));
        // Un premier plan qui change pendant `entre` : `Change`.
        let mut b = FauxBureau::avec_appli();
        let mut g = garde(&mut b);
        b.uia_ouverte = true;
        b.vol_apres_le_focus = Some((1, pp(2, 100, vec![IdFenetre(1)])));
        let mut vol =
            |_: &PremierPlan, _: &[Processus], b: &mut dyn Bureau| -> Result<u32, Arret> {
                let _ = b.lire_le_focus();
                Ok(100)
            };
        assert_eq!(
            garder_l_unite(&mut g, &mut b, Some(&mut vol)),
            Ok(Avant::Change)
        );
    }
    #[test]
    fn activer_vers_keepassxc_est_permis() {
        let mut b = avec_keepassxc_par_explorer();
        let i = x(&mut b, "activer --fenetre KeePassXC");
        assert_eq!(
            i,
            Issue::fait(vec![
                "[Fenetre] <Base.kdbx - KeePassXC> processus=KeePassXC pid=60 premier-plan=oui"
                    .into()
            ])
        );
    }
    #[test]
    fn verrou_demande_5_s() {
        let mut b = FauxBureau::avec_appli();
        x(&mut b, "touche --fenetre appli-essai Tab");
        assert_eq!(compte(&b, &AppelFaux::PrendreVerrou(Duree(5000))), 1);
    }
    #[test]
    fn activer_prend_le_verrou() {
        let mut b = FauxBureau::avec_appli();
        x(&mut b, "activer --fenetre appli-essai");
        assert_eq!(compte(&b, &AppelFaux::PrendreVerrou(Duree(5000))), 1);
    }
    #[test]
    fn verrou_occupe_refuse_en_1_sans_rien_envoyer() {
        let mut b = FauxBureau::avec_appli();
        b.verrou = Ok(EtatVerrou::Occupe);
        let i = x(&mut b, "touche --fenetre appli-essai Tab");
        assert_eq!(
            i,
            Issue::arret(Arret::Refus(
                "un autre geste est en cours depuis 5 s".into()
            ))
        );
        assert!(!appele(&b, |a| matches!(a, AppelFaux::EtatSession)));
        assert!(aucun_geste(&b));
    }
    #[test]
    fn verrou_abandonne_compte_comme_pris() {
        let mut b = FauxBureau::avec_appli();
        b.verrou = Ok(EtatVerrou::Repris);
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai Tab").code,
            Code::Fait
        );
        assert_eq!(b.envois().len(), 1);
    }
    #[test]
    fn poste_verrouille_par_cas() {
        for (bureau, drapeaux, etat, verrouille) in [
            (
                Some("Default"),
                Some(WTS_DEVERROUILLE),
                Some(WTS_ACTIF),
                false,
            ),
            (
                Some("Winlogon"),
                Some(WTS_DEVERROUILLE),
                Some(WTS_ACTIF),
                true,
            ),
            (None, Some(WTS_DEVERROUILLE), Some(WTS_ACTIF), true),
            (Some("Default"), Some(WTS_VERROUILLE), Some(WTS_ACTIF), true),
            (Some("Default"), Some(WTS_INCONNU), Some(WTS_ACTIF), false),
            (Some("Default"), None, None, false),
            (None, None, None, true),
            (Some("Default"), Some(WTS_DEVERROUILLE), Some(4), true),
            (Some("Default"), Some(WTS_INCONNU), Some(4), true),
        ] {
            let mut b = FauxBureau::avec_appli();
            b.session = EtatSession {
                bureau_d_entree: bureau.map(Into::into),
                drapeaux,
                etat,
            };
            let i = x(&mut b, "touche --fenetre appli-essai Tab");
            let cas = format!("{bureau:?} {drapeaux:?} {etat:?}");
            if verrouille {
                assert_eq!(i.erreur.as_deref(), Some("poste verrouillé"), "{cas}");
                assert!(aucun_geste(&b), "{cas}");
            } else {
                assert_eq!(i.code, Code::Fait, "{cas}");
            }
        }
    }
    #[test]
    fn niveau_plus_haut_refuse_en_1() {
        let mut b = FauxBureau::avec_appli();
        b.niveau_cible = Some(0x3000);
        let i = x(&mut b, "touche --fenetre appli-essai Tab");
        assert_eq!(
            i,
            Issue::arret(Arret::Refus("fenêtre plus élevée que pilote".into()))
        );
        assert!(aucun_geste(&b));
        // Le niveau lu est celui de P, le processus de la fenêtre retenue, puis celui de pilote.
        assert_eq!(compte(&b, &AppelFaux::Niveau(Some(100))), 1);
        assert_eq!(compte(&b, &AppelFaux::Niveau(None)), 1);
    }
    #[test]
    fn niveau_egal_ou_plus_bas_passe() {
        for cible in [0x2000, 0x1000] {
            let mut b = FauxBureau::avec_appli();
            b.niveau_cible = Some(cible);
            assert_eq!(
                x(&mut b, "touche --fenetre appli-essai Tab").code,
                Code::Fait,
                "{cible:#X}"
            );
        }
    }
    #[test]
    fn niveau_illisible_refuse_en_1() {
        let illisible = Issue::arret(Arret::Refus("niveau d'intégrité illisible".into()));
        let mut b = FauxBureau::avec_appli();
        b.niveau_cible = None;
        assert_eq!(x(&mut b, "touche --fenetre appli-essai Tab"), illisible);
        assert!(aucun_geste(&b));
        let mut b = FauxBureau::avec_appli();
        b.niveau_pilote = None;
        assert_eq!(x(&mut b, "touche --fenetre appli-essai Tab"), illisible);
        assert!(aucun_geste(&b));
    }
    #[test]
    fn refuse_si_un_modificateur_est_enfonce() {
        let mut b = FauxBureau::avec_appli();
        b.touches_avant = vec![0xA0];
        let i = x(&mut b, "touche --fenetre appli-essai Tab");
        assert_eq!(
            i,
            Issue::arret(Arret::Refus("touche de modification enfoncée".into()))
        );
        assert!(aucun_geste(&b));
    }
    #[test]
    fn modificateurs_revus_apres_l_activation() {
        let mut b = FauxBureau::avec_appli();
        b.premier_plan = None;
        b.touches_apres = vec![vk::MAJ_G];
        let i = x(&mut b, "touche --fenetre appli-essai Tab");
        assert_eq!(
            i,
            Issue::arret(Arret::Refus("touche de modification enfoncée".into()))
        );
        assert!(appele(&b, |a| matches!(a, AppelFaux::Demande(_))));
        assert!(!une_touche_envoyee(&b));
    }
    #[test]
    fn verrou_avant_le_poste_verrouille() {
        let mut b = FauxBureau::avec_appli();
        b.verrou = Ok(EtatVerrou::Occupe);
        b.session = session_verrouillee();
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai Tab")
                .erreur
                .as_deref(),
            Some("un autre geste est en cours depuis 5 s")
        );
    }
    #[test]
    fn poste_verrouille_avant_le_niveau() {
        let mut b = FauxBureau::avec_appli();
        b.session = session_verrouillee();
        b.niveau_cible = Some(0x3000);
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai Tab")
                .erreur
                .as_deref(),
            Some("poste verrouillé")
        );
    }
    #[test]
    fn niveau_avant_les_modificateurs() {
        let mut b = FauxBureau::avec_appli();
        b.niveau_cible = Some(0x3000);
        b.touches_avant = vec![vk::MAJ_G];
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai Tab")
                .erreur
                .as_deref(),
            Some("fenêtre plus élevée que pilote")
        );
    }
    #[test]
    fn modificateurs_avant_l_activation() {
        let mut b = FauxBureau::avec_appli();
        b.touches_avant = vec![vk::MAJ_G];
        b.reduction = Reduction::JusquARestaurer;
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai Tab")
                .erreur
                .as_deref(),
            Some("touche de modification enfoncée")
        );
        assert!(!appele(&b, |a| matches!(a, AppelFaux::Restaurer(_))));
    }
    // Verr. Maj se lit après les touches enfoncées.
    #[test]
    fn modificateurs_avant_verr_maj() {
        let mut b = FauxBureau::avec_appli();
        b.touches_avant = vec![vk::MAJ_G];
        b.verr_maj = Some(true);
        assert_eq!(
            x(
                &mut b,
                "taper --fenetre appli-essai --comme-au-clavier --texte a"
            )
            .erreur
            .as_deref(),
            Some("touche de modification enfoncée")
        );
    }
    // Chaque garde à sa place, et rien d'autre : l'ordre entier des appels d'un `taper
    // --comme-au-clavier` qui passe, d'un seul caractère.
    #[test]
    fn ordre_complet_des_appels() {
        let mut b = FauxBureau::avec_appli();
        let i = x(
            &mut b,
            "taper --fenetre appli-essai --comme-au-clavier --texte a",
        );
        assert_eq!(i, Issue::fait(vec![]));
        assert_eq!(
            b.appels,
            vec![
                AppelFaux::OuvrirJournal,
                AppelFaux::Fenetres,
                AppelFaux::Processus,
                AppelFaux::PrendreVerrou(Duree(5000)),
                AppelFaux::EtatSession,
                AppelFaux::Niveau(Some(100)),
                AppelFaux::Niveau(None),
                AppelFaux::TouchesEnfoncees,
                AppelFaux::VerrMaj,
                AppelFaux::EstReduite,
                AppelFaux::PremierPlan,
                AppelFaux::Processus,
                AppelFaux::PremierPlan,
                AppelFaux::Fenetres,
                AppelFaux::Processus,
                AppelFaux::TouchesEnfoncees,
                AppelFaux::PremierPlan,
                AppelFaux::Processus,
                AppelFaux::PremierPlan,
                AppelFaux::Envoi(vec![t(0x41, 0x10, false), t(0x41, 0x10, true)]),
                AppelFaux::Attendre(Duree(5)),
                AppelFaux::Ajout(format!("{TETE}taper\tappli-essai\t0\t1\n")),
            ]
        );
    }
    // `fenetres` lit les fenêtres, puis l'instantané des processus, puis le premier plan, et rien
    // d'autre ; ses lignes sont celles d'ADR-0006, « Les sorties de la tranche 1 ».
    #[test]
    fn fenetres_ecrit_ses_lignes_sans_les_gardes() {
        let mut b = FauxBureau::avec_appli();
        b.processus.push(p(50, 4, "explorer.exe", Some(1)));
        b.fenetres.push(f(2, 50, "Documents"));
        assert_eq!(
            x(&mut b, "fenetres"),
            Issue::fait(vec![
                "[Fenetre] <Appli d'essai> processus=appli-essai pid=100 premier-plan=oui".into(),
                "[Fenetre] <Documents> processus=explorer pid=50".into(),
            ])
        );
        assert_eq!(
            b.appels,
            vec![
                AppelFaux::OuvrirJournal,
                AppelFaux::Fenetres,
                AppelFaux::Processus,
                AppelFaux::PremierPlan,
                AppelFaux::Ajout(format!("{TETE}fenetres\t\t0\t\n")),
            ]
        );
    }
    // Aucune fenêtre : 2, et le journal ne nomme aucun processus, faute de fenêtre retenue.
    #[test]
    fn aucune_fenetre_sort_en_2_sans_processus_au_journal() {
        let mut b = FauxBureau::avec_appli();
        let i = x(&mut b, "touche --fenetre absent Tab");
        assert_eq!(
            i,
            Issue::arret(Arret::Introuvable("aucune fenêtre de « absent »".into()))
        );
        assert!(!appele(&b, |a| matches!(a, AppelFaux::PrendreVerrou(_))));
        assert!(aucun_geste(&b));
        assert_eq!(b.journal, vec![format!("{TETE}touche\t\t2\t\n")]);
    }
    #[test]
    fn constantes_par_leur_valeur() {
        assert_eq!(ATTENTE_DU_VERROU, Duree(5_000));
        assert_eq!(CADENCE, Duree(5));
        assert_eq!(CADENCE_KEEPASSXC, Duree(100));
        assert_eq!(
            [WTS_VERROUILLE, WTS_DEVERROUILLE, WTS_INCONNU, WTS_ACTIF],
            [0, 1, -1, 0]
        );
    }

    // L'activation et l'envoi.

    #[test]
    fn activer_ne_fait_rien_si_le_premier_plan_est_accepte() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(x(&mut b, "activer --fenetre appli-essai").code, Code::Fait);
        assert!(!appele(&b, |a| matches!(
            a,
            AppelFaux::Demande(_) | AppelFaux::Envoi(_)
        )));
    }
    #[test]
    fn activer_quand_une_autre_fenetre_de_p_a_le_premier_plan() {
        let mut b = FauxBureau::avec_appli();
        b.premier_plan = Some(pp(2, 100, vec![]));
        assert_eq!(x(&mut b, "activer --fenetre appli-essai").code, Code::Fait);
        assert_eq!(
            gestes(&b),
            vec![
                AppelFaux::Envoi(vec![Evenement::SourisNulle]),
                AppelFaux::Demande(IdFenetre(1))
            ]
        );
    }
    #[test]
    fn activer_essaie_le_mouvement_nul_puis_alt_entourant() {
        let mut b = FauxBureau::avec_appli();
        b.premier_plan = Some(pp(2, 100, vec![]));
        b.accord = Accord::ApresAlt;
        assert_eq!(x(&mut b, "activer --fenetre appli-essai").code, Code::Fait);
        assert_eq!(
            gestes(&b),
            vec![
                AppelFaux::Envoi(vec![Evenement::SourisNulle]),
                AppelFaux::Demande(IdFenetre(1)),
                AppelFaux::Envoi(alt_entourant()),
                AppelFaux::Demande(IdFenetre(1)),
            ]
        );
        // La première demande se sonde toutes les 100 ms, 1 s au plus, avant Alt.
        assert_eq!(compte(&b, &AppelFaux::Attendre(Duree(100))), 10);
        assert_eq!(ecoule(&b), 1_000);
    }
    #[test]
    fn activer_attend_que_les_modificateurs_soient_relaches() {
        let mut b = FauxBureau::avec_appli();
        b.premier_plan = Some(pp(2, 100, vec![]));
        b.accord = Accord::ApresAlt;
        b.alt_tenue = Duree(30);
        assert_eq!(x(&mut b, "activer --fenetre appli-essai").code, Code::Fait);
        assert_eq!(
            apres_alt(&b)[..8],
            [
                AppelFaux::TouchesEnfoncees,
                AppelFaux::Attendre(Duree(10)),
                AppelFaux::TouchesEnfoncees,
                AppelFaux::Attendre(Duree(10)),
                AppelFaux::TouchesEnfoncees,
                AppelFaux::Attendre(Duree(10)),
                AppelFaux::TouchesEnfoncees,
                AppelFaux::Demande(IdFenetre(1)),
            ]
        );
        let mut b = FauxBureau::avec_appli();
        b.premier_plan = Some(pp(2, 100, vec![]));
        b.accord = Accord::ApresAlt;
        b.alt_tenue = TOUJOURS;
        assert_eq!(
            x(&mut b, "activer --fenetre appli-essai"),
            Issue::arret(Arret::Refus("touche de modification enfoncée".into()))
        );
        let apres = apres_alt(&b);
        assert!(!apres.iter().any(|a| matches!(a, AppelFaux::Demande(_))));
        // La sonde des modificateurs : toutes les 10 ms, 500 ms au plus.
        assert_eq!(
            apres
                .iter()
                .filter(|a| **a == AppelFaux::Attendre(Duree(10)))
                .count(),
            50
        );
    }
    #[test]
    fn activer_ne_frappe_jamais_alt_seule() {
        let scenarios: [fn(&mut FauxBureau); 8] = [
            |_| {},
            |b| b.premier_plan = Some(pp(2, 100, vec![])),
            |b| {
                b.premier_plan = None;
                b.accord = Accord::ApresAlt;
            },
            |b| {
                b.premier_plan = None;
                b.accord = Accord::Jamais;
            },
            |b| {
                b.premier_plan = None;
                b.accord = Accord::ApresAlt;
                b.alt_tenue = Duree(30);
            },
            |b| {
                b.premier_plan = None;
                b.accord = Accord::ApresAlt;
                b.alt_tenue = TOUJOURS;
            },
            |b| {
                b.premier_plan = None;
                b.reduction = Reduction::JusquARestaurer;
            },
            |b| b.reduction = Reduction::Toujours,
        ];
        let mut alt_envoyee = false;
        for (n, regler) in scenarios.iter().enumerate() {
            let mut b = FauxBureau::avec_appli();
            regler(&mut b);
            x(&mut b, "activer --fenetre appli-essai");
            for lot in b.envois() {
                let vks: Vec<u8> = touches(&lot).iter().map(|&(v, _)| v).collect();
                assert!(
                    vks.is_empty() || !vks.iter().all(|v| vk::MODIFICATEURS.contains(v)),
                    "scénario {n} : {lot:?}"
                );
                alt_envoyee |= vks.contains(&vk::ALT_G);
            }
        }
        assert!(alt_envoyee);
    }
    #[test]
    fn activer_restaure_une_fenetre_reduite() {
        let mut b = FauxBureau::avec_appli();
        b.reduction = Reduction::JusquARestaurer;
        b.premier_plan = None;
        assert_eq!(x(&mut b, "activer --fenetre appli-essai").code, Code::Fait);
        assert_eq!(
            gestes(&b),
            vec![
                AppelFaux::Restaurer(IdFenetre(1)),
                AppelFaux::Envoi(vec![Evenement::SourisNulle]),
                AppelFaux::Demande(IdFenetre(1)),
            ]
        );
    }
    #[test]
    fn activer_attend_une_restauration_tardive() {
        // La restauration part sans attendre la fenêtre visée : celle-ci reste réduite un temps
        // après `restaurer`, et la sonde l'attend au lieu de refuser.
        let mut b = FauxBureau::avec_appli();
        b.reduction = Reduction::Tardive(Duree(250));
        b.premier_plan = None;
        assert_eq!(x(&mut b, "activer --fenetre appli-essai").code, Code::Fait);
        assert_eq!(
            gestes(&b),
            vec![
                AppelFaux::Restaurer(IdFenetre(1)),
                AppelFaux::Envoi(vec![Evenement::SourisNulle]),
                AppelFaux::Demande(IdFenetre(1)),
            ]
        );
        // Réduite à 0, 100 et 200 ms après la restauration, restaurée à 300 ms.
        assert_eq!(compte(&b, &AppelFaux::Attendre(Duree(100))), 3);
    }
    #[test]
    fn activer_refuse_une_fenetre_qui_reste_reduite() {
        let mut b = FauxBureau::avec_appli();
        b.reduction = Reduction::Toujours;
        assert_eq!(
            x(&mut b, "activer --fenetre appli-essai"),
            Issue::arret(Arret::Refus("Windows a refusé le premier plan".into()))
        );
        assert_eq!(gestes(&b), vec![AppelFaux::Restaurer(IdFenetre(1))]);
        // La restauration se sonde toutes les 100 ms, 2 s au plus.
        assert_eq!(compte(&b, &AppelFaux::Attendre(Duree(100))), 20);
        assert_eq!(ecoule(&b), 2_000);
    }
    #[test]
    fn activer_refuse_quand_windows_refuse() {
        let mut b = FauxBureau::avec_appli();
        b.premier_plan = None;
        b.accord = Accord::Jamais;
        assert_eq!(
            x(&mut b, "activer --fenetre appli-essai"),
            Issue::arret(Arret::Refus("Windows a refusé le premier plan".into()))
        );
        assert_eq!(
            gestes(&b),
            vec![
                AppelFaux::Envoi(vec![Evenement::SourisNulle]),
                AppelFaux::Demande(IdFenetre(1)),
                AppelFaux::Envoi(alt_entourant()),
                AppelFaux::Demande(IdFenetre(1)),
            ]
        );
        assert_eq!(compte(&b, &AppelFaux::Attendre(Duree(100))), 20);
        assert_eq!(ecoule(&b), 2_000);
    }
    #[test]
    fn refus_rejuge_apres_l_activation() {
        let mut b = FauxBureau::avec_appli();
        b.enfant_tardif = Some(p(7, 4, "SystemSettings.exe", Some(1)));
        let i = x(&mut b, "touche --fenetre appli-essai Tab");
        assert_eq!(
            i,
            Issue::arret(Arret::Refus(
                "fenêtre refusée : processus SystemSettings".into()
            ))
        );
        assert_eq!(compte(&b, &AppelFaux::Fenetres), 2);
        assert!(!une_touche_envoyee(&b));
    }
    #[test]
    fn refus_rejuge_avant_les_modificateurs_revus() {
        let mut b = FauxBureau::avec_appli();
        b.reduction = Reduction::JusquARestaurer;
        b.enfant_tardif = Some(p(7, 4, "SystemSettings.exe", Some(1)));
        b.touches_apres = vec![vk::MAJ_G];
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai Tab")
                .erreur
                .as_deref(),
            Some("fenêtre refusée : processus SystemSettings")
        );
        assert!(!une_touche_envoyee(&b));
    }
    // `activer` rejuge la liste de refus, mais pas la règle de KeePassXC, qui ne vise que
    // `touche` et `taper`.
    #[test]
    fn activer_rejuge_le_refus_sans_la_regle_de_keepassxc() {
        let mut b = FauxBureau::avec_appli();
        b.enfant_tardif = Some(p(7, 4, "SystemSettings.exe", Some(1)));
        assert_eq!(
            x(&mut b, "activer --fenetre appli-essai").erreur.as_deref(),
            Some("fenêtre refusée : processus SystemSettings")
        );
        let mut b = FauxBureau::avec_appli();
        b.enfant_tardif = Some(p(300, 4, "KeePassXC.exe", Some(1)));
        assert_eq!(x(&mut b, "activer --fenetre appli-essai").code, Code::Fait);
    }
    // W relue est la fenêtre de même HWND et de même processus : absente, ou son HWND repris par un
    // autre processus, la frappe ne part pas.
    #[test]
    fn w_disparue_apres_l_activation_sort_en_2() {
        for relue in [
            vec![],
            vec![f(1, 555, "Appli d'essai")],
            vec![f(3, 100, "Appli d'essai")],
        ] {
            let mut b = FauxBureau::avec_appli();
            b.relecture = Some(relue.clone());
            assert_eq!(
                x(&mut b, "touche --fenetre appli-essai Tab"),
                Issue::arret(Arret::Introuvable(
                    "aucune fenêtre de « appli-essai »".into()
                )),
                "{relue:?}"
            );
            assert!(!une_touche_envoyee(&b), "{relue:?}");
        }
    }
    #[test]
    fn activer_ecrit_la_ligne_de_la_fenetre() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "activer --fenetre appli-essai").sortie,
            vec!["[Fenetre] <Appli d'essai> processus=appli-essai pid=100 premier-plan=oui"]
        );
    }
    // Un dialogue possédé par W au premier plan est accepté sans demande ; W n'a pas le premier
    // plan, et sa ligne ne le dit pas.
    #[test]
    fn activer_vers_un_dialogue_de_w_au_premier_plan() {
        let mut b = FauxBureau::avec_appli();
        b.processus.push(p(101, 100, "fils.exe", Some(6)));
        b.premier_plan = Some(pp(9, 101, vec![IdFenetre(1)]));
        assert_eq!(
            x(&mut b, "activer --fenetre appli-essai"),
            Issue::fait(vec![
                "[Fenetre] <Appli d'essai> processus=appli-essai pid=100".into()
            ])
        );
        assert!(aucun_geste(&b));
    }
    // Chaque unité part juste après la dernière lecture du premier plan, faite après l'instantané
    // des processus, lui-même lu après une première lecture du premier plan : rien d'autre ne
    // s'intercale entre le dernier contrôle et l'envoi.
    #[test]
    fn premier_plan_verifie_avant_chaque_unite() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "taper --fenetre appli-essai --texte abc").code,
            Code::Fait
        );
        assert_eq!(b.envois().len(), 3);
        assert!(premier_plan_juste_avant(&b), "{:?}", b.appels);
    }
    #[test]
    fn la_frappe_attend_5_ms_entre_deux_unites() {
        let mut b = FauxBureau::avec_appli();
        x(&mut b, "taper --fenetre appli-essai --texte abc");
        let envois: Vec<usize> = (0..b.appels.len())
            .filter(|&i| matches!(b.appels[i], AppelFaux::Envoi(_)))
            .collect();
        assert_eq!(envois.len(), 3);
        for paire in envois.windows(2) {
            assert!(b.appels[paire[0]..paire[1]].contains(&AppelFaux::Attendre(Duree(5))));
        }
    }
    #[test]
    fn taper_s_arrete_quand_le_premier_plan_change() {
        let mut b = FauxBureau::avec_appli();
        b.vol = Some((3, pp(50, 555, vec![])));
        let i = x(&mut b, "taper --fenetre appli-essai --texte abcdefghij");
        assert_eq!(
            i,
            Issue::arret(Arret::Refus(
                "le premier plan a changé : 3 unités sur 10 sont parties".into()
            ))
        );
        assert_eq!(b.envois().len(), 3);
    }
    // Une fenêtre qui prend le premier plan pendant la lecture de l'instantané des processus, après
    // le contrôle du premier plan, ne reçoit rien : le premier plan se relit après l'instantané, et
    // l'unité ne part que s'il n'a pas changé.
    #[test]
    fn vol_pendant_l_instantane_n_envoie_rien_au_voleur() {
        let mut b = FauxBureau::avec_appli();
        b.vol_pendant_l_instantane = Some((1, pp(50, 555, vec![])));
        let i = x(&mut b, "taper --fenetre appli-essai --texte abc");
        assert_eq!(
            i,
            Issue::arret(Arret::Refus(
                "le premier plan a changé : 1 unités sur 3 sont parties".into()
            ))
        );
        assert_eq!(b.envois().len(), 1);
    }
    #[test]
    fn une_combinaison_part_en_un_seul_envoi() {
        let mut b = FauxBureau::avec_appli();
        x(&mut b, "touche --fenetre appli-essai Ctrl+Maj+Tab");
        let envois = b.envois();
        assert_eq!(envois.len(), 1);
        assert_eq!(envois[0].len(), 6);
        assert_eq!(
            touches(&envois[0]),
            [
                (0xA2, false),
                (0xA0, false),
                (0x09, false),
                (0x09, true),
                (0xA0, true),
                (0xA2, true)
            ]
        );
    }
    #[test]
    fn touche_fois_repete_la_suite() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai Tab Entree --fois 2").code,
            Code::Fait
        );
        let tab = vec![t(0x09, 0x0F, false), t(0x09, 0x0F, true)];
        let entree = vec![t(0x0D, 0x1C, false), t(0x0D, 0x1C, true)];
        assert_eq!(b.envois(), vec![tab.clone(), entree.clone(), tab, entree]);
    }
    #[test]
    fn envoi_incomplet_sort_en_3() {
        let mut b = FauxBureau::avec_appli();
        b.insere_au_plus = Some(0);
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai Tab"),
            Issue::arret(Arret::Echec(
                "échec du système : SendInput a inséré 0 événements sur 2".into()
            ))
        );
    }
    // Un envoi de l'activation que `SendInput` n'insère pas du tout (UIPI, quand une fenêtre plus
    // élevée a le premier plan) ne sort pas en 3 : l'activation suit son cours, et se juge au
    // premier plan relu, qui ne vient pas.
    #[test]
    fn activation_non_inseree_se_juge_au_premier_plan() {
        let mut b = FauxBureau::avec_appli();
        b.premier_plan = None;
        b.insere_au_plus = Some(0);
        assert_eq!(
            x(&mut b, "activer --fenetre appli-essai"),
            Issue::arret(Arret::Refus("Windows a refusé le premier plan".into()))
        );
        assert_eq!(
            gestes(&b),
            vec![
                AppelFaux::Envoi(vec![Evenement::SourisNulle]),
                AppelFaux::Demande(IdFenetre(1)),
                AppelFaux::Envoi(alt_entourant()),
                AppelFaux::Demande(IdFenetre(1)),
            ]
        );
    }
    // Un mouvement nul que `SendInput` n'insère pas, puis une demande que Windows accorde : la
    // commande réussit.
    #[test]
    fn mouvement_nul_non_insere_puis_premier_plan_accorde() {
        let mut b = FauxBureau::avec_appli();
        b.premier_plan = None;
        b.accord = Accord::ATouteDemande;
        b.insere_au_plus = Some(0);
        assert_eq!(
            x(&mut b, "activer --fenetre appli-essai"),
            Issue::fait(vec![
                "[Fenetre] <Appli d'essai> processus=appli-essai pid=100 premier-plan=oui".into()
            ])
        );
        assert_eq!(
            gestes(&b),
            vec![
                AppelFaux::Envoi(vec![Evenement::SourisNulle]),
                AppelFaux::Demande(IdFenetre(1)),
            ]
        );
    }
    // Une insertion partielle de l'Alt entourant reste un échec du système, après le relâchement
    // d'Alt gauche, que précède 0xE8 enfoncée puis relâchée : jamais Alt relâchée seule. Que le
    // début inséré ait aussi enfoncé 0xE8 ou non, le relâchement est le même : la frappe de 0xE8 qui
    // le commence relâche aussi 0xE8 restée enfoncée. Aucune demande ne suit.
    #[test]
    fn alt_entourant_insere_en_partie_relache_puis_sort_en_3() {
        for k in 1..=3 {
            let mut b = FauxBureau::avec_appli();
            b.premier_plan = None;
            b.accord = Accord::ApresAlt;
            b.insertions = VecDeque::from([1, k]);
            assert_eq!(
                x(&mut b, "activer --fenetre appli-essai"),
                Issue::arret(Arret::Echec(format!(
                    "échec du système : SendInput a inséré {k} événements sur 4 ; relâchement : 3 \
                     sur 3"
                ))),
                "{k}"
            );
            assert_eq!(
                gestes(&b),
                vec![
                    AppelFaux::Envoi(vec![Evenement::SourisNulle]),
                    AppelFaux::Demande(IdFenetre(1)),
                    AppelFaux::Envoi(alt_entourant()),
                    AppelFaux::Envoi(vec![
                        t(0xE8, 0, false),
                        t(0xE8, 0, true),
                        t(0xA4, 0x38, true)
                    ]),
                ],
                "{k}"
            );
        }
    }
    // Une combinaison insérée en partie : ce que son début a enfoncé, et pas relâché, se relâche
    // d'un seul envoi, dans l'ordre inverse de l'enfoncement, sans garde du premier plan, puis la
    // commande sort en 3 en disant les deux insertions.
    #[test]
    fn combinaison_inseree_en_partie_relache_dans_l_ordre_inverse() {
        let ctrl = |relachee| t(0xA2, 0x1D, relachee);
        let maj = |relachee| t(0xA0, 0x2A, relachee);
        let tab = |relachee| t(0x09, 0x0F, relachee);
        for (k, relachement) in [
            (1, vec![ctrl(true)]),
            (2, vec![maj(true), ctrl(true)]),
            (3, vec![tab(true), maj(true), ctrl(true)]),
            (4, vec![maj(true), ctrl(true)]),
            (5, vec![ctrl(true)]),
        ] {
            let mut b = FauxBureau::avec_appli();
            b.insertions = VecDeque::from([k]);
            let p = relachement.len();
            assert_eq!(
                x(&mut b, "touche --fenetre appli-essai Ctrl+Maj+Tab"),
                Issue::arret(Arret::Echec(format!(
                    "échec du système : SendInput a inséré {k} événements sur 6 ; relâchement : \
                     {p} sur {p}"
                ))),
                "{k}"
            );
            let combinaison = vec![
                ctrl(false),
                maj(false),
                tab(false),
                tab(true),
                maj(true),
                ctrl(true),
            ];
            assert_eq!(b.envois(), vec![combinaison, relachement], "{k}");
            // Le relâchement part juste après l'envoi partiel, sans lecture du premier plan.
            let apres: Vec<&AppelFaux> = b
                .appels
                .iter()
                .skip_while(|a| !matches!(a, AppelFaux::Envoi(_)))
                .collect();
            assert!(
                matches!(
                    apres[..],
                    [
                        AppelFaux::Envoi(_),
                        AppelFaux::Envoi(_),
                        AppelFaux::Ajout(_)
                    ]
                ),
                "{k} : {apres:?}"
            );
        }
    }
    // Un caractère d'AltGr tapé par la disposition, inséré en partie : 0xE8 enfoncée puis relâchée
    // précède l'Alt droite relâchée, qui garde son balayage étendu, puis Ctrl gauche.
    #[test]
    fn altgr_insere_en_partie_frappe_0xe8_avant_l_alt_droite() {
        let mut b = FauxBureau::avec_appli();
        b.insertions = VecDeque::from([2]);
        assert_eq!(
            x(
                &mut b,
                "taper --fenetre appli-essai --comme-au-clavier --texte @"
            ),
            Issue::arret(Arret::Echec(
                "échec du système : SendInput a inséré 2 événements sur 6 ; relâchement : 4 sur 4"
                    .into()
            ))
        );
        let alt_droite_relachee = Evenement::Touche {
            vk: 0xA5,
            scan: 0x38,
            etendue: true,
            relachee: true,
        };
        assert_eq!(
            b.envois()[1],
            vec![
                t(0xE8, 0, false),
                t(0xE8, 0, true),
                alt_droite_relachee,
                t(0xA2, 0x1D, true)
            ]
        );
    }
    // Une unité UTF-16 insérée en partie se relâche par son unité ; quand le début inséré n'a rien
    // laissé enfoncé, aucun relâchement ne part, et le message est celui de l'envoi seul.
    #[test]
    fn unicode_insere_en_partie_relache_son_unite() {
        let unicode = |unite, relachee| Evenement::Unicode { unite, relachee };
        let mut b = FauxBureau::avec_appli();
        b.insertions = VecDeque::from([3]);
        assert_eq!(
            x(&mut b, "taper --fenetre appli-essai --texte 😀"),
            Issue::arret(Arret::Echec(
                "échec du système : SendInput a inséré 3 événements sur 4 ; relâchement : 1 sur 1"
                    .into()
            ))
        );
        assert_eq!(b.envois()[1], vec![unicode(0xDE00, true)]);
        let mut b = FauxBureau::avec_appli();
        b.insertions = VecDeque::from([2]);
        assert_eq!(
            x(&mut b, "taper --fenetre appli-essai --texte 😀"),
            Issue::arret(Arret::Echec(
                "échec du système : SendInput a inséré 2 événements sur 4".into()
            ))
        );
        assert_eq!(b.envois().len(), 1);
    }
    // Le relâchement lui-même inséré en partie : la commande sort toujours en 3, et le message dit
    // combien de relâchements sont partis.
    #[test]
    fn relachement_insere_en_partie_sort_en_3() {
        let mut b = FauxBureau::avec_appli();
        b.insertions = VecDeque::from([2, 1]);
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai Ctrl+Maj+Tab"),
            Issue::arret(Arret::Echec(
                "échec du système : SendInput a inséré 2 événements sur 6 ; relâchement : 1 sur 2"
                    .into()
            ))
        );
        assert_eq!(b.envois().len(), 2);
    }
    // Un bouton enfoncé dans le début inséré, et pas relâché, se relâche ; un bouton déjà relâché,
    // un déplacement et un cran de molette ne relâchent rien. Touches et boutons mêlés se relâchent
    // dans l'ordre inverse de leurs enfoncements. Deux boutons restés enfoncés se relâchent chacun
    // de son côté, le dernier enfoncé d'abord : un bouton droit relâché en gauche le laisserait
    // enfoncé pour tout le poste.
    #[test]
    fn relachements_relachent_les_boutons() {
        let debut = [
            Evenement::Pointeur { x: 1, y: 2 },
            Evenement::Bouton {
                droit: false,
                relache: false,
            },
        ];
        assert_eq!(
            relachements(&debut, &mut |_| 0),
            vec![Evenement::Bouton {
                droit: false,
                relache: true
            }]
        );
        let droit = [
            Evenement::Bouton {
                droit: true,
                relache: false,
            },
            Evenement::Bouton {
                droit: true,
                relache: true,
            },
            Evenement::Molette { delta: -CRAN },
        ];
        assert!(relachements(&droit, &mut |_| 0).is_empty());
        let meles = [
            t(0xA2, 0x1D, false),
            Evenement::Bouton {
                droit: false,
                relache: false,
            },
            Evenement::Bouton {
                droit: true,
                relache: true,
            },
            Evenement::SourisNulle,
        ];
        assert_eq!(
            relachements(&meles, &mut |_| 0),
            vec![
                Evenement::Bouton {
                    droit: false,
                    relache: true
                },
                t(0xA2, 0x1D, true)
            ]
        );
        let deux = [
            Evenement::Bouton {
                droit: false,
                relache: false,
            },
            Evenement::Bouton {
                droit: true,
                relache: false,
            },
        ];
        assert_eq!(
            relachements(&deux, &mut |_| 0),
            vec![
                Evenement::Bouton {
                    droit: true,
                    relache: true
                },
                Evenement::Bouton {
                    droit: false,
                    relache: true
                }
            ]
        );
    }
    // Un clic inséré en partie : le bouton que son début a enfoncé se relâche d'un seul envoi, et
    // l'échec du système dit les deux insertions.
    #[test]
    fn un_clic_insere_en_partie_relache_son_bouton() {
        let mut b = FauxBureau::avec_appli();
        b.insertions = VecDeque::from([1]);
        let lot = [
            Evenement::Pointeur { x: 100, y: 200 },
            Evenement::Bouton {
                droit: false,
                relache: false,
            },
            Evenement::Bouton {
                droit: false,
                relache: true,
            },
        ];
        assert_eq!(
            insertion_complete(&mut b, &lot, 2),
            Err(Arret::Echec(
                "échec du système : SendInput a inséré 2 événements sur 3 ; relâchement : 1 sur 1"
                    .into()
            ))
        );
        assert_eq!(
            b.envois(),
            vec![vec![Evenement::Bouton {
                droit: false,
                relache: true
            }]]
        );
    }
    // Pendant la frappe, un envoi que Windows n'insère pas du tout se juge au premier plan relu :
    // une fenêtre qui l'a pris fait sortir en 1, avec le compte des unités parties avant lui.
    #[test]
    fn zero_insere_pendant_la_frappe_quand_le_premier_plan_change_sort_en_1() {
        let mut b = FauxBureau::avec_appli();
        b.insertions = VecDeque::from([2, 2, 0]);
        b.vol = Some((3, pp(50, 555, vec![])));
        assert_eq!(
            x(&mut b, "taper --fenetre appli-essai --texte abcde"),
            Issue::arret(Arret::Refus(
                "le premier plan a changé : 2 unités sur 5 sont parties".into()
            ))
        );
        assert_eq!(b.envois().len(), 3);
    }
    // Le premier plan relu encore accepté, un envoi que Windows n'insère pas du tout reste un échec
    // du système : rien n'explique le refus.
    #[test]
    fn zero_insere_pendant_la_frappe_premier_plan_accepte_sort_en_3() {
        let mut b = FauxBureau::avec_appli();
        b.insertions = VecDeque::from([2, 0]);
        assert_eq!(
            x(&mut b, "taper --fenetre appli-essai --texte abc"),
            Issue::arret(Arret::Echec(
                "échec du système : SendInput a inséré 0 événements sur 2".into()
            ))
        );
        assert_eq!(b.envois().len(), 2);
        assert!(
            b.appels.ends_with(&[
                AppelFaux::Envoi(vec![
                    Evenement::Unicode {
                        unite: 0x62,
                        relachee: false
                    },
                    Evenement::Unicode {
                        unite: 0x62,
                        relachee: true
                    }
                ]),
                AppelFaux::PremierPlan,
                AppelFaux::Processus,
                AppelFaux::PremierPlan,
                AppelFaux::Ajout(format!("{TETE}taper\tappli-essai\t3\t3\n")),
            ]),
            "{:?}",
            b.appels
        );
    }
    #[test]
    fn touche_barre_passe_par_la_disposition() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai barre").code,
            Code::Fait
        );
        assert_eq!(
            b.envois()
                .iter()
                .map(|lot| touches(lot))
                .collect::<Vec<_>>(),
            vec![vec![
                (0xA0, false),
                (0xBF, false),
                (0xBF, true),
                (0xA0, true)
            ]]
        );
    }
    // Un caractère nommé s'écrit seul : accompagné de Ctrl, Maj ou Alt, son lot n'est pas formé, et
    // l'arrêt est celui d'`analyser_touche`, qui le refuse avant.
    #[test]
    fn caractere_nomme_avec_un_modificateur_est_inconnu() {
        let seul = Combinaison {
            ctrl: false,
            maj: false,
            alt: false,
            touche: NomTouche::Barre,
        };
        for (c, nom) in [
            (Combinaison { ctrl: true, ..seul }, "Ctrl+barre"),
            (
                Combinaison {
                    maj: true,
                    touche: NomTouche::Interrogation,
                    ..seul
                },
                "Maj+interrogation",
            ),
            (Combinaison { alt: true, ..seul }, "Alt+barre"),
            (
                Combinaison {
                    ctrl: true,
                    maj: true,
                    alt: true,
                    touche: NomTouche::Interrogation,
                },
                "Ctrl+Maj+Alt+interrogation",
            ),
        ] {
            let mut b = FauxBureau::avec_appli();
            assert_eq!(
                lot_de_combinaison(&c, &mut b),
                Err(Arret::Usage(format!("touche inconnue : {nom}"))),
                "{nom}"
            );
        }
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            touches(&lot_de_combinaison(&seul, &mut b).unwrap_or_default()),
            [(0xA0, false), (0xBF, false), (0xBF, true), (0xA0, true)]
        );
    }
    #[test]
    fn comme_au_clavier_refuse_avant_tout_envoi() {
        let mut b = FauxBureau::avec_appli();
        b.premier_plan = None;
        let i = x(
            &mut b,
            "taper --fenetre appli-essai --comme-au-clavier --texte añ",
        );
        assert_eq!(
            i,
            Issue::arret(Arret::Refus("caractère absent du clavier : « ñ »".into()))
        );
        assert_eq!(b.envois(), vec![vec![Evenement::SourisNulle]]);
    }
    #[test]
    fn comme_au_clavier_refuse_quand_verr_maj_est_allumee() {
        let mut b = FauxBureau::avec_appli();
        b.verr_maj = Some(true);
        assert_eq!(
            x(
                &mut b,
                "taper --fenetre appli-essai --comme-au-clavier --texte a"
            ),
            Issue::arret(Arret::Refus("Verr. Maj est allumée".into()))
        );
        assert!(aucun_geste(&b));
        for s in [
            "taper --fenetre appli-essai --texte a",
            "touche --fenetre appli-essai barre",
        ] {
            let mut b = FauxBureau::avec_appli();
            b.verr_maj = Some(true);
            assert_eq!(x(&mut b, s).code, Code::Fait, "{s}");
        }
    }
    #[test]
    fn verr_maj_illisible_refuse() {
        let mut b = FauxBureau::avec_appli();
        b.verr_maj = None;
        assert_eq!(
            x(
                &mut b,
                "taper --fenetre appli-essai --texte a --comme-au-clavier"
            ),
            Issue::arret(Arret::Refus("Verr. Maj illisible".into()))
        );
        assert!(aucun_geste(&b));
        assert!(appele(&b, |a| *a == AppelFaux::VerrMaj));
        for s in [
            "taper --fenetre appli-essai --texte a",
            "touche --fenetre appli-essai barre",
        ] {
            let mut b = FauxBureau::avec_appli();
            b.verr_maj = None;
            assert_eq!(x(&mut b, s).code, Code::Fait, "{s}");
            assert!(!appele(&b, |a| *a == AppelFaux::VerrMaj), "{s}");
        }
    }
    // Par la disposition, chaque unité passe par `lot_clavier` : Entrée et Tab sans modificateur,
    // un CRLF en une seule Entrée.
    #[test]
    fn comme_au_clavier_frappe_chaque_unite() {
        let mut b = FauxBureau::avec_appli();
        b.fichiers = vec![(PathBuf::from("t.txt"), b"A\r\n\ta".to_vec())];
        assert_eq!(
            x(
                &mut b,
                "taper --fenetre appli-essai --comme-au-clavier --fichier t.txt"
            )
            .code,
            Code::Fait
        );
        assert_eq!(
            b.envois(),
            vec![
                vec![
                    t(0xA0, 0x2A, false),
                    t(0x41, 0x10, false),
                    t(0x41, 0x10, true),
                    t(0xA0, 0x2A, true)
                ],
                vec![t(0x0D, 0x1C, false), t(0x0D, 0x1C, true)],
                vec![t(0x09, 0x0F, false), t(0x09, 0x0F, true)],
                vec![t(0x41, 0x10, false), t(0x41, 0x10, true)],
            ]
        );
    }
    // Sans la disposition, un caractère part par son unité UTF-16, et la longueur au journal compte
    // les caractères, non les octets.
    #[test]
    fn taper_sans_la_disposition_part_en_unicode() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "taper --fenetre appli-essai --texte été").code,
            Code::Fait
        );
        let unicode = |unite, relachee| Evenement::Unicode { unite, relachee };
        assert_eq!(
            b.envois(),
            vec![
                vec![unicode(0xE9, false), unicode(0xE9, true)],
                vec![unicode(0x74, false), unicode(0x74, true)],
                vec![unicode(0xE9, false), unicode(0xE9, true)],
            ]
        );
        assert_eq!(b.journal, vec![format!("{TETE}taper\tappli-essai\t0\t3\n")]);
    }
    // Un fichier lisible se décode, son saut de ligne final retiré, et un CRLF part en une Entrée ;
    // l'entrée standard se lit de même.
    #[test]
    fn taper_lit_un_fichier_et_l_entree() {
        let mut b = FauxBureau::avec_appli();
        b.fichiers = vec![(PathBuf::from("f.txt"), b"a\r\nb\n".to_vec())];
        assert_eq!(
            x(&mut b, "taper --fenetre appli-essai --fichier f.txt").code,
            Code::Fait
        );
        let unicode = |unite, relachee| Evenement::Unicode { unite, relachee };
        assert_eq!(
            b.envois(),
            vec![
                vec![unicode(0x61, false), unicode(0x61, true)],
                vec![t(0x0D, 0x1C, false), t(0x0D, 0x1C, true)],
                vec![unicode(0x62, false), unicode(0x62, true)],
            ]
        );
        assert_eq!(b.journal, vec![format!("{TETE}taper\tappli-essai\t0\t4\n")]);
        let mut b = FauxBureau::avec_appli();
        b.entree = Some(b"xy".to_vec());
        assert_eq!(x(&mut b, "taper --fenetre appli-essai -").code, Code::Fait);
        assert_eq!(b.envois().len(), 2);
    }
    // Le chemin d'un fichier illisible s'échappe : le message tient en une ligne.
    #[test]
    fn fichier_illisible_echappe_son_chemin() {
        let mut b = FauxBureau::avec_appli();
        let args: Vec<OsString> = [
            "pilote",
            "taper",
            "--fenetre",
            "appli-essai",
            "--fichier",
            "a\nb>c",
        ]
        .map(Into::into)
        .into();
        assert_eq!(
            executer(&args, &mut b),
            Issue::arret(Arret::Usage(r"fichier illisible : a\nb\>c".into()))
        );
    }
    #[test]
    fn sous_commande_pas_encore_livree_sort_en_64() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "fermer --fenetre x"),
            Issue::arret(Arret::Usage("pas encore livrée : fermer".into()))
        );
        assert_eq!(b.journal, vec![format!("{TETE}fermer\t\t64\t\n")]);
        // Le journal s'ouvre, puis reçoit la ligne : rien ne lit une fenêtre.
        assert_eq!(
            b.appels,
            vec![
                AppelFaux::OuvrirJournal,
                AppelFaux::Ajout(format!("{TETE}fermer\t\t64\t\n")),
            ]
        );
    }
    // Une sous-commande que clap accepte est une commande valide : elle exige le journal, et sort
    // en 1 s'il ne s'ouvre pas, avant de dire qu'elle n'est pas encore livrée.
    #[test]
    fn pas_encore_livree_exige_le_journal() {
        let mut b = FauxBureau::avec_appli();
        b.journal_ferme = true;
        assert_eq!(
            x(&mut b, "fermer --fenetre x"),
            Issue::arret(Arret::Refus(
                "journal inaccessible : ouvert dans une autre application ?".into()
            ))
        );
        assert_eq!(b.appels, vec![AppelFaux::OuvrirJournal]);
        assert!(b.journal.is_empty());
    }
    #[test]
    fn lecture_ratee_sort_en_3() {
        let mut b = FauxBureau::avec_appli();
        b.erreur_fenetres = Some(ErreurSysteme("EnumWindows".into()));
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai Tab"),
            Issue::arret(Arret::Echec("échec du système : EnumWindows".into()))
        );
        assert!(aucun_geste(&b));
    }
    // Une lecture des processus ou une prise du verrou qui échouent sortent de même en 3, leur
    // texte échappé.
    #[test]
    fn processus_et_verrou_illisibles_sortent_en_3() {
        let mut b = FauxBureau::avec_appli();
        b.erreur_processus = Some(ErreurSysteme("CreateToolhelp32Snapshot\n5".into()));
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai Tab"),
            Issue::arret(Arret::Echec(
                r"échec du système : CreateToolhelp32Snapshot\n5".into()
            ))
        );
        assert!(aucun_geste(&b));
        let mut b = FauxBureau::avec_appli();
        b.verrou = Err(ErreurSysteme("CreateMutexW".into()));
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai Tab"),
            Issue::arret(Arret::Echec("échec du système : CreateMutexW".into()))
        );
        assert!(aucun_geste(&b));
    }

    // Le journal dans `executer`.

    #[test]
    fn chaque_appel_a_sa_ligne_meme_refuse() {
        let mut b = FauxBureau::avec_appli();
        b.session = session_verrouillee();
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai Tab").code,
            Code::Refus
        );
        assert_eq!(b.journal, vec![format!("{TETE}touche\tappli-essai\t1\t\n")]);
    }
    #[test]
    fn appel_mal_forme_a_sa_ligne_sans_ses_arguments() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "taper --fenetre xyz --txt secret").code,
            Code::Usage
        );
        assert_eq!(b.journal.len(), 1);
        assert!(b.journal[0].contains("\ttaper\t"));
        assert!(!b.journal[0].contains("secret"));
        assert!(!b.journal[0].contains("xyz"));
    }
    #[test]
    fn aide_a_sa_ligne_si_le_journal_s_ouvre() {
        let mut b = FauxBureau::avec_appli();
        let i = x(&mut b, "--help");
        assert_eq!(i.code, Code::Fait);
        assert!(!i.sortie.is_empty());
        assert_eq!(b.journal, vec![format!("{TETE}aide\t\t0\t\n")]);
        let mut b = FauxBureau::avec_appli();
        b.journal_ferme = true;
        assert_eq!(x(&mut b, "--help").code, Code::Fait);
        assert!(b.journal.is_empty());
    }
    // La version s'écrit en une ligne sur la sortie standard ; l'aide d'une sous-commande ne
    // remplit ni le processus ni la longueur.
    #[test]
    fn version_et_aide_de_taper() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "--version"),
            Issue::fait(vec![format!("pilote {VERSION}")])
        );
        assert_eq!(b.journal, vec![format!("{TETE}version\t\t0\t\n")]);
        let mut b = FauxBureau::avec_appli();
        let i = x(&mut b, "taper --help");
        assert_eq!(i.code, Code::Fait);
        assert!(i.sortie.len() > 1, "{:?}", i.sortie);
        assert_eq!(b.journal, vec![format!("{TETE}taper\t\t0\t\n")]);
    }
    #[test]
    fn aucune_ligne_ne_porte_un_texte_tape() {
        let mut b = FauxBureau::avec_appli();
        x(&mut b, "taper --fenetre appli-essai --texte secret-d-essai");
        assert_eq!(b.journal.len(), 1);
        assert!(
            b.journal[0].ends_with("\tappli-essai\t0\t14\n"),
            "{:?}",
            b.journal
        );
        assert!(!b.journal[0].contains("secret"));
    }
    #[test]
    fn ajout_au_journal_rate_apres_un_geste_sort_en_3() {
        let mut b = FauxBureau::avec_appli();
        b.ajout_rate = true;
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai Tab"),
            Issue::arret(Arret::Echec(
                "échec du système : le journal n'a pas reçu sa ligne".into()
            ))
        );
        assert_eq!(b.envois().len(), 1);
    }
    // Sans geste, une ligne que le journal refuse ne change pas le code : un refus, une lecture
    // ou une activation qui n'a rien eu à faire gardent le leur.
    #[test]
    fn ajout_rate_sans_geste_garde_le_code() {
        for (s, code) in [
            ("touche --fenetre appli-essai Alt+Tab", Code::Refus),
            ("fenetres", Code::Fait),
            ("activer --fenetre appli-essai", Code::Fait),
        ] {
            let mut b = FauxBureau::avec_appli();
            b.ajout_rate = true;
            assert_eq!(x(&mut b, s).code, code, "{s}");
            assert!(appele(&b, |a| matches!(a, AppelFaux::Ajout(_))), "{s}");
        }
        let mut b = FauxBureau::avec_appli();
        b.ajout_rate = true;
        b.session = session_verrouillee();
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai Tab")
                .erreur
                .as_deref(),
            Some("poste verrouillé")
        );
    }
    // Un échec du système survenu après un geste garde son propre message quand le journal perd
    // aussi sa ligne, qu'il la refuse ou que son écriture panique.
    #[test]
    fn echec_garde_son_message_quand_le_journal_rate() {
        let regler: [fn(&mut FauxBureau); 2] =
            [|b| b.ajout_rate = true, |b| b.ajout_panique = true];
        for (n, perdre_la_ligne) in regler.iter().enumerate() {
            let mut b = FauxBureau::avec_appli();
            perdre_la_ligne(&mut b);
            b.insere_au_plus = Some(1);
            assert_eq!(
                x(&mut b, "touche --fenetre appli-essai Tab"),
                Issue::arret(Arret::Echec(
                    "échec du système : SendInput a inséré 1 événements sur 2 ; relâchement : 1 \
                     sur 1"
                        .into()
                )),
                "réglage {n}"
            );
            assert_eq!(b.envois().len(), 2, "réglage {n}");
            assert!(b.journal.is_empty(), "réglage {n}");
        }
    }
    #[test]
    fn panique_sort_en_3_avec_sa_ligne() {
        let mut b = FauxBureau::avec_appli();
        b.fenetres_panique = true;
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai Tab"),
            Issue::arret(Arret::Echec("échec du système : panique".into()))
        );
        assert_eq!(b.journal, vec![format!("{TETE}touche\t\t3\t\n")]);
    }
    // Une panique pendant l'écriture de la ligne finale ne sort pas d'`executer` : la ligne est
    // perdue, comme un ajout refusé, et après un geste le code est 3.
    #[test]
    fn panique_du_journal_apres_un_geste_sort_en_3() {
        let mut b = FauxBureau::avec_appli();
        b.ajout_panique = true;
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai Tab"),
            Issue::arret(Arret::Echec(
                "échec du système : le journal n'a pas reçu sa ligne".into()
            ))
        );
        assert_eq!(b.envois().len(), 1);
        assert_eq!(
            b.appels
                .iter()
                .filter(|a| matches!(a, AppelFaux::Ajout(_)))
                .count(),
            1
        );
        assert!(b.journal.is_empty());
    }
    // Sans geste, la panique du journal ne change pas l'issue : l'aide, dont le journal s'ouvre à
    // la ligne finale, un refus, une lecture et une activation qui n'a rien eu à faire rendent ce
    // qu'ils rendent quand le journal reçoit sa ligne.
    #[test]
    fn panique_du_journal_sans_geste_garde_l_issue() {
        for s in [
            "--help",
            "touche --fenetre appli-essai Alt+Tab",
            "fenetres",
            "activer --fenetre appli-essai",
        ] {
            let attendue = x(&mut FauxBureau::avec_appli(), s);
            let mut b = FauxBureau::avec_appli();
            b.ajout_panique = true;
            assert_eq!(x(&mut b, s), attendue, "{s}");
            assert!(appele(&b, |a| matches!(a, AppelFaux::Ajout(_))), "{s}");
        }
    }
    // Une panique du corps, puis celle du journal : l'issue reste la seule erreur de la panique.
    #[test]
    fn panique_du_corps_puis_du_journal_garde_son_message() {
        let mut b = FauxBureau::avec_appli();
        b.fenetres_panique = true;
        b.ajout_panique = true;
        assert_eq!(
            x(&mut b, "touche --fenetre appli-essai Tab"),
            Issue::arret(Arret::Echec("échec du système : panique".into()))
        );
    }
}
