//! Mobilité internationale (socle 39, lot ST9) : la section de la fiche d'un dossier et le bloc « organisme
//! étranger ». Le serveur dit ce qui manque et si le départ est possible ; l'écran affiche ses refus tels quels.

use chrono::NaiveDate;
use ent_types::stages_mobilite::*;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Niveau, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_en_phrase;

fn libelle_piece(code: &str) -> &'static str {
    match code {
        "ast" => "Autorisation de sortie du territoire (élève mineur)",
        "assurance_rapatriement" => "Assurance rapatriement",
        "assurance_rc" => "Responsabilité civile à l'étranger",
        "ariane" => "Inscription sur Ariane",
        "convention_bilingue" => "Convention bilingue signée",
        "contact_urgence" => "Contact d'urgence",
        _ => "Pièce",
    }
}

fn choix(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

fn rempli(s: String) -> Option<String> {
    Some(s.trim().to_string()).filter(|s| !s.is_empty())
}

#[component]
pub fn SectionMobilite(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let donnees =
        LocalResource::new(move || async move { session::client().stages_mobilite(id).await });
    view! {
        <section class="stg-groupe" aria-labelledby="stg-h-mobilite">
            <h2 id="stg-h-mobilite">"Mobilité internationale"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de la mobilité…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(m)) => view! { <Contenu id=id m=m ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Contenu(id: Uuid, m: MobiliteDto, ecriture: Ecriture) -> impl IntoView {
    let peut = m.peut_agir;
    if !m.declaree {
        return view! {
            <p class="texte-attenue">"Ce stage se déroule en France."</p>
            {peut.then(|| view! { <Declaration id=id pays=String::new() langue=String::new() ecriture=ecriture/> })}
        }
        .into_any();
    }
    let manquants: Vec<&str> = m.manquants.iter().map(|c| libelle_piece(c)).collect();
    let identifiant = match (&m.organisme_identifiant_type, &m.organisme_identifiant) {
        (Some(t), Some(i)) => format!("Organisme étranger : {t} {i}"),
        _ => "Identifiant national de l'organisme à renseigner sur sa fiche.".to_string(),
    };
    let pays = m.pays.clone().unwrap_or_default();
    let langue = m.convention_langue.clone().unwrap_or_default();
    view! {
        <p>{format!("Pays : {pays}. {identifiant}")}</p>
        {m.organisme_id.map(|o| view! { <p><a href=format!("/web/stages/organismes/{o}")>"Fiche de l'organisme"</a></p> })}
        {match m.depart_le {
            Some(d) => view! { <p>{format!("Départ enregistré le {}.", date_en_phrase(d))}</p> }.into_any(),
            None => ().into_any(),
        }}
        {if manquants.is_empty() {
            view! { <Alerte niveau=Niveau::Succes titre="Toutes les pièces exigées avant le départ sont là."/> }.into_any()
        } else {
            view! {
                <Alerte niveau=Niveau::Avertissement titre="Départ bloqué : l'élève reste attendu au lycée.">
                    <ul>{manquants.iter().map(|c| view! { <li>{*c}</li> }).collect_view()}</ul>
                </Alerte>
            }.into_any()
        }}
        <ul class="stg-liste">
            {m.pieces.iter().map(|p| view! {
                <li class="stg-carte">
                    <LignePiece id=id p=p.clone() peut=peut ecriture=ecriture/>
                </li>
            }).collect_view()}
        </ul>
        <h3>"Contacts d'urgence"</h3>
        <ul class="stg-liste">
            {m.contacts.iter().map(|c| view! {
                <li class="stg-carte">{format!("{} ({}) : {}", c.nom, c.lien, c.telephone)}</li>
            }).collect_view()}
        </ul>
        {peut.then(|| view! { <NouveauContact id=id existants=m.contacts.clone() ecriture=ecriture/> })}
        {(peut && m.depart_possible && m.depart_le.is_none()).then(|| view! {
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().stages_depart_mobilite(id).await?;
                    Ok("Départ enregistré.".to_string())
                });
            })>"Enregistrer le départ"</Bouton>
        })}
        {peut.then(|| view! { <Declaration id=id pays=pays.clone() langue=langue.clone() ecriture=ecriture/> })}
        {(peut && m.depart_le.is_none()).then(|| view! { <Retrait id=id ecriture=ecriture/> })}
    }
    .into_any()
}

#[component]
fn Declaration(id: Uuid, pays: String, langue: String, ecriture: Ecriture) -> impl IntoView {
    let pays = RwSignal::new(pays);
    let langue = RwSignal::new(langue);
    let envoyer = move |_| {
        let b = DeclarerMobiliteBody {
            pays: pays.get_untracked(),
            convention_langue: rempli(langue.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client().stages_declarer_mobilite(id, &b).await?;
            Ok("Mobilité enregistrée.".to_string())
        });
    };
    view! {
        <h3>"Stage à l'étranger"</h3>
        <ChampTexte id="stg-mob-pays" libelle="Pays (code à deux lettres)" valeur=pays/>
        <ChampTexte id="stg-mob-langue" libelle="Seconde langue de la convention (code à deux lettres, facultatif)" valeur=langue/>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>
            "Enregistrer la mobilité"
        </Bouton>
    }
}

#[component]
fn Retrait(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let envoyer = move |_| {
        let b = RetirerMobiliteBody {
            motif: motif.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().stages_retirer_mobilite(id, &b).await?;
            Ok("Mobilité retirée.".to_string())
        });
    };
    view! {
        <ChampTexte id="stg-mob-motif" libelle="Déclarée à tort ? Dites pourquoi" valeur=motif/>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>
            "Retirer la mobilité"
        </Bouton>
    }
}

#[component]
fn LignePiece(id: Uuid, p: PieceMobiliteDto, peut: bool, ecriture: Ecriture) -> impl IntoView {
    let code = p.code.clone();
    let etat = RwSignal::new(p.etat.clone());
    let reference = RwSignal::new(p.reference.clone().unwrap_or_default());
    let fin = RwSignal::new(p.valide_jusqu_au.map(|d| d.to_string()).unwrap_or_default());
    let motif = RwSignal::new(p.motif.clone().unwrap_or_default());
    let (libelle_etat, ton) = match p.etat.as_str() {
        "verifiee" => ("Vérifiée", TonEtat::Ok),
        "recue" => ("Reçue, à vérifier", TonEtat::Neutre),
        "sans_objet" => ("Sans objet", TonEtat::Neutre),
        _ => ("Manquante", TonEtat::Mal),
    };
    let ariane = p.code == "ariane";
    let mut etats = vec![
        ("manquante", "Manquante"),
        ("recue", "Reçue, à vérifier"),
        ("verifiee", "Vérifiée"),
    ];
    if ariane {
        etats.push(("sans_objet", "Sans objet"));
    }
    let envoyer = {
        let code = code.clone();
        move |_: ()| {
            let code = code.clone();
            let b = PieceMobiliteBody {
                etat: etat.get_untracked(),
                reference: rempli(reference.get_untracked()),
                valide_jusqu_au: NaiveDate::parse_from_str(&fin.get_untracked(), "%Y-%m-%d").ok(),
                motif: rempli(motif.get_untracked()),
            };
            ecriture.lancer(async move {
                session::client()
                    .stages_piece_mobilite(id, &code, &b)
                    .await?;
                Ok("Pièce enregistrée.".to_string())
            });
        }
    };
    view! {
        <strong>{libelle_piece(&p.code)}</strong>" "
        <Badge libelle=libelle_etat.to_string() ton=ton/>
        {(!p.exigee).then(|| view! { <span class="texte-attenue">" (non exigée)"</span> })}
        {peut.then(|| view! {
            <Selection id=format!("stg-p-etat-{code}") libelle="État" valeur=etat options=choix(&etats)/>
            <ChampTexte id=format!("stg-p-ref-{code}") libelle="Référence du document ou du contrat" valeur=reference/>
            <ChampTexte id=format!("stg-p-fin-{code}") libelle="Valable jusqu'au" valeur=fin genre="date"/>
            {ariane.then(|| view! { <ChampTexte id="stg-p-motif-ariane" libelle="Motif si sans objet" valeur=motif/> })}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer.clone())>
                "Enregistrer"
            </Bouton>
        })}
    }
}

#[component]
fn NouveauContact(
    id: Uuid,
    existants: Vec<ContactUrgenceDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let nom = RwSignal::new(String::new());
    let lien = RwSignal::new(String::new());
    let telephone = RwSignal::new(String::new());
    let existants = StoredValue::new(existants);
    let envoyer = move |liste: Vec<ContactUrgenceDto>, message: &'static str| {
        let b = ContactsUrgenceBody { contacts: liste };
        ecriture.lancer(async move {
            session::client().stages_contacts_urgence(id, &b).await?;
            Ok(message.to_string())
        });
    };
    let ajouter = move |_| {
        let mut liste = existants.get_value();
        liste.push(ContactUrgenceDto {
            nom: nom.get_untracked(),
            lien: lien.get_untracked(),
            telephone: telephone.get_untracked(),
            email: None,
        });
        envoyer(liste, "Contact ajouté.");
    };
    let vider = move |_| envoyer(Vec::new(), "Contacts retirés.");
    view! {
        <ChampTexte id="stg-u-nom" libelle="Nom" valeur=nom/>
        <ChampTexte id="stg-u-lien" libelle="Lien avec l'élève" valeur=lien/>
        <ChampTexte id="stg-u-tel" libelle="Téléphone" valeur=telephone genre="tel"/>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(ajouter)>
            "Ajouter ce contact"
        </Bouton>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(vider)>
            "Retirer tous les contacts"
        </Bouton>
    }
}

/// Sur la fiche d'un organisme : le déclarer étranger (identifiant national à la place du SIRET).
#[component]
pub fn BlocEtranger(id: Uuid, version: i32, pays: String, ecriture: Ecriture) -> impl IntoView {
    let pays = RwSignal::new(if pays == "FR" { String::new() } else { pays });
    let type_id = RwSignal::new(String::new());
    let identifiant = RwSignal::new(String::new());
    let envoyer = move |_| {
        let b = OrganismeEtrangerBody {
            version,
            pays: pays.get_untracked(),
            identifiant_type: type_id.get_untracked(),
            identifiant: identifiant.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().stages_organisme_etranger(id, &b).await?;
            Ok("Organisme étranger enregistré.".to_string())
        });
    };
    view! {
        <h2 class="stg-titre-section">"Organisme étranger"</h2>
        <ChampTexte id="stg-et-pays" libelle="Pays (code à deux lettres)" valeur=pays/>
        <ChampTexte id="stg-et-type" libelle="Nature de l'identifiant national" valeur=type_id/>
        <ChampTexte id="stg-et-num" libelle="Identifiant national" valeur=identifiant/>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>
            "Enregistrer comme organisme étranger"
        </Bouton>
    }
}
