//! Envois par lot (socle 7, lot D7) : certificats ou attestations d'une classe ou d'un niveau, tout de suite ou à une
//! date choisie, puis les plis à poster. Aperçu obligatoire avant tout envoi.

use chrono::{NaiveDate, TimeZone, Utc};
use ent_types::documents_lots::{ApercuLotDto, DemandeLotDto, LotDto};
use ent_web_api::lien_impression_envoi;
use ent_web_ui::{Bouton, ChampTexte, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// La demande saisie. Une date illisible est une erreur : elle ne doit jamais devenir un envoi immédiat. Une date choisie
/// part le matin (7 h UTC).
pub fn demande(
    nature: &str,
    classe: &str,
    niveau: &str,
    date: &str,
) -> Result<DemandeLotDto, String> {
    let texte = |x: &str| Some(x.trim().to_string()).filter(|x| !x.is_empty());
    let (classe, niveau) = (texte(classe), texte(niveau));
    if classe.is_none() && niveau.is_none() {
        return Err("Indiquez une classe ou un niveau.".to_string());
    }
    let programme_le = match date.trim() {
        "" => None,
        d => Some(
            NaiveDate::parse_from_str(d, "%Y-%m-%d")
                .ok()
                .and_then(|d| d.and_hms_opt(7, 0, 0))
                .map(|d| Utc.from_utc_datetime(&d))
                .ok_or("La date d'envoi n'est pas lisible.")?,
        ),
    };
    Ok(DemandeLotDto {
        nature_code: nature.to_string(),
        classe,
        niveau,
        eleve_ids: Vec::new(),
        programme_le,
    })
}

/// Quand partira l'envoi, écrit sur le bouton.
fn quand(date: &str) -> String {
    NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d").map_or_else(
        |_| "maintenant".to_string(),
        |d| format!("le {}", d.format("%d/%m/%Y")),
    )
}

pub fn libelle_etat(l: &LotDto) -> String {
    let avance = format!("{} sur {}", l.emis, l.total - l.ecartes);
    match l.etat.as_str() {
        "valide" => match l.programme_le {
            Some(d) => format!("Programmé le {}", d.format("%d/%m/%Y")),
            None => "Départ imminent".to_string(),
        },
        "en_cours" => format!("En cours : {avance}"),
        "annule" => format!("Annulé ({avance} envoyés)"),
        _ if l.ecartes > 0 => format!("Terminé : {avance}, {} écarté(s)", l.ecartes),
        _ => format!("Terminé : {avance}"),
    }
}

#[component]
pub fn Envois() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let nature = RwSignal::new("eleve.certificat_scolarite".to_string());
    let classe = RwSignal::new(String::new());
    let niveau = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let apercu = RwSignal::new(None::<ApercuLotDto>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().envois_documents().await }
    });
    // Toute modification de la saisie rend l'aperçu périmé.
    Effect::new(move |_| {
        nature.track();
        classe.track();
        niveau.track();
        date.track();
        apercu.set(None);
    });
    let saisie = move || {
        demande(
            &nature.get_untracked(),
            &classe.get_untracked(),
            &niveau.get_untracked(),
            &date.get_untracked(),
        )
    };
    let voir = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        ecriture.lancer(async move {
            let d = saisie().map_err(ent_web_api::ApiError::Invalide)?;
            let a = session::client().envoi_apercu(&d).await?;
            let phrase = format!(
                "{} élève(s) recevront le document, {} écarté(s).",
                a.prets.len(),
                a.ecartes.len()
            );
            apercu.set(Some(a));
            Ok(phrase)
        });
    };
    let envoyer = move |_| {
        ecriture.lancer(async move {
            let d = saisie().map_err(ent_web_api::ApiError::Invalide)?;
            session::client().envoi_creer(&d).await?;
            apercu.set(None);
            Ok(if d.programme_le.is_some() {
                "Envoi programmé.".to_string()
            } else {
                "Envoi enregistré : les documents partent dans la minute.".to_string()
            })
        });
    };
    view! {
        <section aria-labelledby="env-titre">
            <h2 id="env-titre" class="vs-section-titre">"Envoyer à une classe ou un niveau"</h2>
            <RetourEcriture ecriture=ecriture/>
            <form class="ra-formulaire" on:submit=voir novalidate>
                <Selection id="env-nature" libelle="Document" valeur=nature options=vec![
                    ("eleve.certificat_scolarite".to_string(), "Certificat de scolarité".to_string()),
                    ("inscriptions.attestation_inscription".to_string(), "Attestation d'inscription".to_string()),
                ]/>
                <ChampTexte id="env-classe" libelle="Classe" valeur=classe aide="Par exemple 5eB."/>
                <ChampTexte id="env-niveau" libelle="ou niveau" valeur=niveau/>
                <ChampTexte id="env-date" libelle="Date d'envoi (facultatif)" valeur=date genre="date" aide="Vide : tout de suite."/>
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Voir l'aperçu"</Bouton>
            </form>
            {move || apercu.get().map(|a| view! {
                <ul class="ui-liste">
                    {a.ecartes.iter().map(|e| view! {
                        <li class="ui-liste__element">
                            <span class="ui-liste__titre">{format!("{} {}", e.nom, e.prenom)}</span>
                            <span class="texte-attenue">{format!("Écarté : {}", e.motif_ecart.clone().unwrap_or_default())}</span>
                        </li>
                    }).collect_view()}
                </ul>
                {(!a.prets.is_empty()).then(|| view! {
                    <p><Bouton en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>
                        {format!("Envoyer {} à {} élève(s)", quand(&date.get_untracked()), a.prets.len())}
                    </Bouton></p>
                })}
            })}
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun envoi" message="Les envois par lot apparaîtront ici."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <p><Bouton variante=Variante::Discret on_click=Callback::new(move |_| version.update(|v| *v += 1))>"Actualiser l'avancement"</Bouton></p>
                    <ul class="ui-liste">
                        {l.into_iter().map(|x| view! { <LigneEnvoi l=x ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneEnvoi(l: LotDto, ecriture: Ecriture) -> impl IntoView {
    let id = l.id;
    let ouvert = matches!(l.etat.as_str(), "valide" | "en_cours");
    let a_imprimer = l.emis > 0;
    let annuler = move |_| {
        ecriture.lancer(async move {
            session::client().envoi_annuler(id).await?;
            Ok("Envoi arrêté. Les documents déjà partis restent envoyés.".to_string())
        });
    };
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{l.libelle.clone()}</span>
                <span class="texte-attenue">{libelle_etat(&l)}</span>
                {(l.ecartes > 0).then(|| view! { <ElevesEcartes lot=id nombre=l.ecartes/> })}
            </div>
            {a_imprimer.then(|| view! {
                <a class="ui-btn ui-btn--secondaire" href=lien_impression_envoi(id, true)>"Plis pour les familles sans compte"</a>
                <a class="ui-btn ui-btn--secondaire" href=lien_impression_envoi(id, false)>"Tous les plis"</a>
            })}
            {ouvert.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(annuler)>"Arrêter"</Bouton>
            })}
        </li>
    }
}

/// Les élèves pour qui l'envoi n'a rien produit, avec la raison : sans cela, personne ne sait qui rattraper.
#[component]
fn ElevesEcartes(lot: uuid::Uuid, nombre: i64) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let detail = LocalResource::new(move || {
        let voir = ouvert.get();
        async move {
            match voir {
                true => Some(session::client().envoi_detail(lot).await),
                false => None,
            }
        }
    });
    view! {
        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.update(|v| *v = !*v))>
            {move || if ouvert.get() { "Masquer les élèves écartés".to_string() } else { format!("Voir les élèves écartés ({nombre})") }}
        </Bouton>
        {move || detail.get().flatten().filter(|_| ouvert.get()).map(|r| match r {
            Ok(d) => view! {
                <ul>
                    {d.ecartes.into_iter().map(|e| view! {
                        <li>{format!(
                            "{} {}{} : {}",
                            e.nom,
                            e.prenom,
                            e.classe.map(|c| format!(" ({c})")).unwrap_or_default(),
                            e.motif_ecart.unwrap_or_else(|| "raison non précisée".to_string())
                        )}</li>
                    }).collect_view()}
                </ul>
            }.into_any(),
            Err(e) => view! { <p class="ui-champ__erreur" role="alert">{e.message_utilisateur()}</p> }.into_any(),
        })}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_saisie_exige_une_cible_et_date_a_sept_heures() {
        assert!(demande("eleve.certificat_scolarite", " ", "", "").is_err());
        let d = demande("eleve.certificat_scolarite", "5eB", "", "2027-09-01").unwrap();
        assert_eq!(d.classe.as_deref(), Some("5eB"));
        assert_eq!(
            d.programme_le.map(|x| x.to_rfc3339()),
            Some("2027-09-01T07:00:00+00:00".to_string())
        );
        assert!(demande("x", "", "5e", "").unwrap().programme_le.is_none());
        // Une date mal écrite ne part surtout pas tout de suite.
        assert!(demande("x", "", "5e", "01/09/2027").is_err());
        assert_eq!(quand("2027-09-01"), "le 01/09/2027");
    }
}
