//! « Classer des scans » (socle 7, lot D11) : `/web/documents/classement`. Le secrétariat choisit ses fichiers numérisés,
//! l'écran propose l'élève d'après le nom du fichier, la personne vérifie puis range tout d'un coup. Chaque dépôt passe
//! par la route du dossier : droit, portée, type et antivirus y sont relus.

pub mod modele;

use ent_web_ui::{Alerte, EnTetePage, Niveau};
use leptos::prelude::*;
use leptos_meta::Title;

#[derive(Clone)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
struct LigneScan {
    fichier: String,
    contenu: Option<String>,
    mime: &'static str,
    eleve: RwSignal<String>,
    etat: RwSignal<String>,
}

/// (identifiant, libellé à l'écran, nom, prénom)
type Eleves = Vec<(uuid::Uuid, String, String, String)>;

#[component]
pub fn PageClassementScans() -> impl IntoView {
    view! {
        <Title text="Classer des scans"/>
        <EnTetePage
            surtitre="Documents".to_string()
            titre="Classer des scans".to_string()
            sous_titre="Choisissez vos fichiers : l'élève est proposé d'après le nom du fichier. Vérifiez, puis rangez tout dans les dossiers.".to_string()
        />
        <Classement/>
    }
}

#[component]
fn Classement() -> impl IntoView {
    let eleves = RwSignal::new(Eleves::new());
    let lignes = RwSignal::new(Vec::<LigneScan>::new());
    let message = RwSignal::new(None::<String>);
    let occupe = RwSignal::new(false);
    let titre = RwSignal::new("Pièce numérisée".to_string());
    let tiroir = RwSignal::new("administratif".to_string());
    charger_eleves(eleves, message);
    view! {
        {move || message.get().map(|m| view! { <Alerte niveau=Niveau::Info titre="À savoir">{m}</Alerte> })}
        <p>
            <label for="titre-scans">"Intitulé des pièces"</label>" "
            <input id="titre-scans" type="text" maxlength="120" prop:value=move || titre.get()
                on:input=move |e| titre.set(event_target_value(&e))/>
            " "
            <label for="tiroir-scans">"Tiroir"</label>" "
            <select id="tiroir-scans" on:change=move |e| tiroir.set(event_target_value(&e))>
                <option value="administratif">"Administratif"</option>
                <option value="scolaire">"Scolaire"</option>
                <option value="famille">"Famille"</option>
                <option value="autre">"Autre"</option>
            </select>
        </p>
        <p>
            <label for="scans">"Fichiers PDF, JPEG ou PNG (40 au plus par fois)"</label>" "
            <input id="scans" type="file" multiple=true accept="application/pdf,image/jpeg,image/png"
                on:change=move |e| lire_fichiers(e, eleves, lignes, message)/>
        </p>
        <datalist id="eleves-scans">
            {move || eleves.get().into_iter().map(|(_, l, _, _)| view! { <option value=l></option> }).collect_view()}
        </datalist>
        {move || (!lignes.get().is_empty()).then(|| view! {
            <table>
                <caption>"Fichiers à ranger"</caption>
                <thead><tr><th scope="col">"Fichier"</th><th scope="col">"Élève"</th><th scope="col">"État"</th></tr></thead>
                <tbody>
                    {lignes.get().into_iter().map(|l| {
                        let (eleve, etat) = (l.eleve, l.etat);
                        view! {
                            <tr>
                                <td>{l.fichier.clone()}</td>
                                <td><input type="text" list="eleves-scans" aria-label=format!("Élève pour {}", l.fichier)
                                    prop:value=move || eleve.get()
                                    on:input=move |e| eleve.set(event_target_value(&e))/></td>
                                <td>{move || etat.get()}</td>
                            </tr>
                        }
                    }).collect_view()}
                </tbody>
            </table>
            <button type="button" disabled=move || occupe.get()
                on:click=move |_| ranger(eleves, lignes, titre, tiroir, occupe)>"Ranger dans les dossiers"</button>
        })}
    }
}

#[cfg(target_arch = "wasm32")]
fn charger_eleves(eleves: RwSignal<Eleves>, message: RwSignal<Option<String>>) {
    use ent_web_api::FiltreListeEleves;
    leptos::task::spawn_local(async move {
        let mut tous = Eleves::new();
        for page in 0..50u32 {
            let f = FiltreListeEleves {
                q: String::new(),
                classe: String::new(),
                statut: "actif".into(),
                pastille: String::new(),
                limite: 100,
                decalage: page * 100,
            };
            match crate::noyau::session::client().eleves_liste(&f).await {
                Ok(l) => {
                    let n = l.eleves.len();
                    tous.extend(l.eleves.into_iter().map(|e| {
                        let classe = e.classe.map(|c| format!(" ({c})")).unwrap_or_default();
                        (
                            e.id,
                            format!("{} {}{classe}", e.nom, e.prenom),
                            e.nom,
                            e.prenom,
                        )
                    }));
                    if n < 100 {
                        break;
                    }
                }
                Err(_) => {
                    message.set(Some("La liste des élèves n'a pas pu être lue.".into()));
                    break;
                }
            }
        }
        eleves.set(tous);
    });
}

#[cfg(target_arch = "wasm32")]
fn lire_fichiers(
    ev: leptos::ev::Event,
    eleves: RwSignal<Eleves>,
    lignes: RwSignal<Vec<LigneScan>>,
    message: RwSignal<Option<String>>,
) {
    let input = event_target::<web_sys::HtmlInputElement>(&ev);
    let Some(liste) = input.files() else { return };
    let fichiers: Vec<web_sys::File> = (0..liste.length().min(modele::FICHIERS_MAX))
        .filter_map(|i| liste.get(i))
        .collect();
    message.set(
        (liste.length() > modele::FICHIERS_MAX)
            .then(|| "Seuls les 40 premiers fichiers sont pris.".to_string()),
    );
    leptos::task::spawn_local(async move {
        let connus: Vec<(String, String)> = eleves
            .get_untracked()
            .iter()
            .map(|e| (e.2.clone(), e.3.clone()))
            .collect();
        let mut nouvelles = Vec::new();
        for f in fichiers {
            let nom = f.name();
            let mime = modele::type_mime(&nom);
            let contenu = match mime {
                Some(_) => wasm_bindgen_futures::JsFuture::from(f.array_buffer())
                    .await
                    .ok()
                    .map(|t| {
                        ent_web_api::base64_encoder(&web_sys::js_sys::Uint8Array::new(&t).to_vec())
                    }),
                None => None,
            };
            let propose = modele::proposer(&nom, &connus)
                .and_then(|i| eleves.get_untracked().get(i).map(|e| e.1.clone()))
                .unwrap_or_default();
            let etat = match (&contenu, propose.is_empty()) {
                (None, _) => "Fichier non accepté",
                (Some(_), true) => "Élève à choisir",
                (Some(_), false) => "Proposé, à vérifier",
            };
            nouvelles.push(LigneScan {
                fichier: nom,
                contenu,
                mime: mime.unwrap_or(""),
                eleve: RwSignal::new(propose),
                etat: RwSignal::new(etat.to_string()),
            });
        }
        lignes.set(nouvelles);
    });
}

/// Seules les lignes dont l'élève est reconnu partent ; une ligne rangée ne repart pas.
#[cfg(target_arch = "wasm32")]
fn ranger(
    eleves: RwSignal<Eleves>,
    lignes: RwSignal<Vec<LigneScan>>,
    titre: RwSignal<String>,
    tiroir: RwSignal<String>,
    occupe: RwSignal<bool>,
) {
    occupe.set(true);
    let (connus, titre, tiroir) = (
        eleves.get_untracked(),
        titre.get_untracked(),
        tiroir.get_untracked(),
    );
    leptos::task::spawn_local(async move {
        for l in lignes.get_untracked() {
            let Some(contenu) = l.contenu.clone() else {
                continue;
            };
            if l.etat.get_untracked() == "Rangé" {
                continue;
            }
            let saisi = l.eleve.get_untracked();
            let mut trouves = connus.iter().filter(|e| e.1 == saisi.trim());
            let (Some(eleve), None) = (trouves.next(), trouves.next()) else {
                l.etat.set("Élève à choisir".into());
                continue;
            };
            let piece = ent_web_api::NouvellePieceEleve {
                titre: format!("{} : {}", titre.trim(), l.fichier)
                    .chars()
                    .take(200)
                    .collect(),
                tiroir: tiroir.clone(),
                confidentialite: "standard".into(),
                mime_type: l.mime.to_string(),
                contenu_base64: contenu,
            };
            match crate::noyau::session::client()
                .deposer_piece_eleve(eleve.0, &piece)
                .await
            {
                Ok(_) => l.etat.set("Rangé".into()),
                Err(e) => l.etat.set(format!("Refusé : {e}")),
            }
        }
        occupe.set(false);
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn charger_eleves(_e: RwSignal<Eleves>, _m: RwSignal<Option<String>>) {}
#[cfg(not(target_arch = "wasm32"))]
fn lire_fichiers(
    _ev: leptos::ev::Event,
    _e: RwSignal<Eleves>,
    _l: RwSignal<Vec<LigneScan>>,
    _m: RwSignal<Option<String>>,
) {
}
#[cfg(not(target_arch = "wasm32"))]
fn ranger(
    _e: RwSignal<Eleves>,
    _l: RwSignal<Vec<LigneScan>>,
    _t: RwSignal<String>,
    _ti: RwSignal<String>,
    _o: RwSignal<bool>,
) {
}
