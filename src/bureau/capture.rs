//! La capture de la seule fenêtre `f` (ADR-0005, « Les captures ») : `PrintWindow` en rendu
//! complet dans une section DIB de 32 bits, en BGRA de haut en bas, puis le cadre de DWM
//! (`DWMWA_EXTENDED_FRAME_BOUNDS`) et la zone cliente, s'ils se lisent. Jamais l'écran : rien ne se
//! copie d'un contexte de périphérique de l'écran, et l'image ne vit que dans la mémoire rendue au
//! domaine, qui la rogne, la juge et l'écrit.
//!
//! Rien ne se décide ici : le rectangle, les pixels, le cadre et la zone sont rendus tels que lus,
//! une lecture ratée en erreur ou en `None`. Le contexte de périphérique et la section DIB se
//! rendent sur tous les chemins, par `Dessin`.

use super::fenetres::rect_de;
use super::fenetres::zone_cliente;
use super::hwnd_de;
use super::taille;
use crate::domaine::bureau::ErreurSysteme;
use crate::domaine::bureau::Image;
use crate::domaine::bureau::Rect;
use crate::domaine::fenetre::IdFenetre;
use core::ffi::c_void;
use windows::Win32::Foundation::HWND;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Dwm::DWMWA_EXTENDED_FRAME_BOUNDS;
use windows::Win32::Graphics::Dwm::DwmGetWindowAttribute;
use windows::Win32::Graphics::Gdi::BI_RGB;
use windows::Win32::Graphics::Gdi::BITMAPINFO;
use windows::Win32::Graphics::Gdi::BITMAPINFOHEADER;
use windows::Win32::Graphics::Gdi::CreateCompatibleDC;
use windows::Win32::Graphics::Gdi::CreateDIBSection;
use windows::Win32::Graphics::Gdi::DIB_RGB_COLORS;
use windows::Win32::Graphics::Gdi::DeleteDC;
use windows::Win32::Graphics::Gdi::DeleteObject;
use windows::Win32::Graphics::Gdi::GdiFlush;
use windows::Win32::Graphics::Gdi::HBITMAP;
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::Graphics::Gdi::HGDIOBJ;
use windows::Win32::Graphics::Gdi::SelectObject;
use windows::Win32::Storage::Xps::PRINT_WINDOW_FLAGS;
use windows::Win32::Storage::Xps::PrintWindow;
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
use windows::Win32::UI::WindowsAndMessaging::PW_RENDERFULLCONTENT;

/// Les bits d'un pixel de la section DIB : bleu, vert, rouge, puis un octet sans objet.
const BITS_PAR_PIXEL: u16 = 32;

/// Les octets d'un pixel de la section DIB.
const OCTETS_PAR_PIXEL: usize = 4;

/// Ce que la capture prend à Windows : un contexte de périphérique en mémoire, puis la section
/// DIB, puis l'objet que le contexte portait avant qu'elle y soit choisie. `Drop` les rend dans
/// l'ordre que GDI exige, sur chaque sortie, sans jamais paniquer : l'objet d'avant rechoisi (une
/// bitmap encore choisie dans un contexte ne se supprime pas), la section supprimée, le contexte
/// supprimé. `HDC` n'a pas de `Free` dans la crate `windows`.
struct Dessin {
    contexte: HDC,
    section: Option<HBITMAP>,
    avant: Option<HGDIOBJ>,
}

impl Drop for Dessin {
    fn drop(&mut self) {
        // SAFETY: le contexte, la section et l'objet d'avant ont été rendus par GDI à cette seule
        // `Dessin`, qui les rend une fois ; un échec de GDI est sans suite, rien d'autre ne les
        // tenant.
        unsafe {
            if let Some(avant) = self.avant.take() {
                SelectObject(self.contexte, avant);
            }
            if let Some(section) = self.section.take() {
                let _ = DeleteObject(HGDIOBJ(section.0));
            }
            let _ = DeleteDC(self.contexte);
        }
    }
}

/// L'image de la fenêtre `f` : son rectangle à l'écran (`GetWindowRect`), ses pixels rendus par
/// `PrintWindow` (`PW_RENDERFULLCONTENT`, qui rend aussi ce que DWM compose, une WebView comprise)
/// dans une section DIB de la taille du rectangle, puis le cadre de DWM et la zone cliente. Les
/// bits ne se lisent qu'après `GdiFlush`, comme `CreateDIBSection` l'exige, et se copient avant que
/// la section soit rendue. Un rectangle sans surface rend l'image qu'il a, sans pixel, que le
/// domaine dit vide : GDI ne bâtit aucune section de taille nulle.
pub fn capturer(f: IdFenetre) -> Result<Image, ErreurSysteme> {
    let fenetre = hwnd_de(f);
    let mut rectangle = RECT::default();
    // SAFETY: `rectangle` vit le temps de l'appel ; une fenêtre qui n'existe plus rend une erreur.
    unsafe { GetWindowRect(fenetre, &raw mut rectangle) }
        .map_err(|e| ErreurSysteme(format!("GetWindowRect : {e}")))?;
    let lue = rect_de(rectangle);
    // La taille de la section et le nombre d'octets copiés viennent des deux mêmes entiers,
    // `largeur` et `hauteur`, de 0 à `i32::MAX`, égaux à la taille lue que l'image rendue porte :
    // la copie ne lit jamais plus que ce que la section porte.
    let trop_grande = || ErreurSysteme("capture : image trop grande".into());
    let largeur = i32::try_from(lue.largeur).map_err(|_| trop_grande())?;
    let hauteur = i32::try_from(lue.hauteur).map_err(|_| trop_grande())?;
    let octets = usize::try_from(largeur)
        .ok()
        .zip(usize::try_from(hauteur).ok())
        .and_then(|(l, h)| l.checked_mul(h)?.checked_mul(OCTETS_PAR_PIXEL))
        .ok_or_else(trop_grande)?;
    if octets == 0 {
        return Ok(Image {
            largeur: lue.largeur,
            hauteur: lue.hauteur,
            bgra: Vec::new(),
            fenetre: lue,
            cadre: cadre(fenetre),
            client: zone_cliente(f),
        });
    }

    // SAFETY: sans contexte donné, GDI en crée un en mémoire, compatible avec l'écran, que
    // `Dessin` supprime.
    let contexte = unsafe { CreateCompatibleDC(None) };
    if contexte.is_invalid() {
        return Err(ErreurSysteme("CreateCompatibleDC".into()));
    }
    let mut dessin = Dessin {
        contexte,
        section: None,
        avant: None,
    };
    // Une hauteur négative range les lignes de haut en bas ; `BI_RGB` sur 32 bits, sans palette,
    // donne des pixels BGRA.
    let forme = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: taille::<BITMAPINFOHEADER>(),
            biWidth: largeur,
            biHeight: -hauteur,
            biPlanes: 1,
            biBitCount: BITS_PAR_PIXEL,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = core::ptr::null_mut();
    // SAFETY: `forme` et `bits` vivent le temps de l'appel ; sans section de fichier, GDI alloue
    // les bits et les tient jusqu'à la suppression de la bitmap, que `Dessin` fait.
    let section = unsafe {
        CreateDIBSection(
            Some(contexte),
            &raw const forme,
            DIB_RGB_COLORS,
            &raw mut bits,
            None,
            0,
        )
    }
    // GDI ne pose pas toujours la dernière erreur du fil : celle que la crate en tire dirait alors
    // « l'opération a réussi », et le nom de l'appel suffit.
    .map_err(|_| ErreurSysteme("CreateDIBSection".into()))?;
    dessin.section = Some(section);
    if bits.is_null() {
        return Err(ErreurSysteme("CreateDIBSection : aucun bit".into()));
    }
    // SAFETY: le contexte et la section sont ceux de `dessin` ; l'objet rendu est celui que le
    // contexte portait, que `Dessin` y rechoisit avant de supprimer la section.
    let avant = unsafe { SelectObject(contexte, HGDIOBJ(section.0)) };
    if avant.is_invalid() {
        return Err(ErreurSysteme("SelectObject".into()));
    }
    dessin.avant = Some(avant);
    imprimer(fenetre, contexte)?;
    // SAFETY: `GdiFlush` ne prend rien ; après lui, `bits` porte les `octets` octets de la section,
    // `largeur` × `hauteur` pixels de 32 bits, sans bourrage, bâtie plus haut sur ces deux mêmes
    // entiers ; la section les tient en vie tant que `dessin` vit, et rien d'autre ne les écrit.
    let bgra = unsafe {
        let _ = GdiFlush();
        core::slice::from_raw_parts(bits.cast::<u8>().cast_const(), octets).to_vec()
    };
    drop(dessin);
    Ok(Image {
        largeur: lue.largeur,
        hauteur: lue.hauteur,
        bgra,
        fenetre: lue,
        cadre: cadre(fenetre),
        client: zone_cliente(f),
    })
}

/// Fait rendre la fenêtre dans le contexte (`PrintWindow`, le rendu complet) ; un retour faux est
/// une erreur.
fn imprimer(fenetre: HWND, contexte: HDC) -> Result<(), ErreurSysteme> {
    // SAFETY: le contexte porte la section de la taille de la fenêtre ; une fenêtre qui n'existe
    // plus rend faux.
    let rendue =
        unsafe { PrintWindow(fenetre, contexte, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)) };
    if rendue.as_bool() {
        Ok(())
    } else {
        Err(ErreurSysteme("PrintWindow".into()))
    }
}

/// Le cadre de DWM de la fenêtre, à l'écran, en pixels physiques (`DWMWA_EXTENDED_FRAME_BOUNDS`) :
/// le rectangle visible, sans l'ombre que porte celui de `GetWindowRect`. `None` s'il ne se lit
/// pas.
fn cadre(fenetre: HWND) -> Option<Rect> {
    let mut cadre = RECT::default();
    // SAFETY: `cadre` est un `RECT`, dont la taille est passée.
    unsafe {
        DwmGetWindowAttribute(
            fenetre,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut cadre).cast::<c_void>(),
            taille::<RECT>(),
        )
    }
    .ok()
    .map(|()| rect_de(cadre))
}
