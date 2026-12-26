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

const SAISIE_INCOMPLETE: &str =
    "Indiquez une classe ou un niveau, et une date lisible (année-mois-jour) si vous en mettez une.";

/// La demande saisie ; `None` si ni classe ni niveau n'est rempli, ou si la date est illisible : une date mal tapée ne
/// doit jamais devenir un envoi immédiat. Une date choisie part à 7 h.
pub fn demande(nature: &str, classe: &str, niveau: &str, date: &str) -> Option<DemandeLotDto> {
    let texte = |x: &str| Some(x.trim().to_string()).filter(|x| !x.is_empty());
    let (classe, niveau) = (texte(classe), texte(niveau));
    if classe.is_none() && niveau.is_none() {
        return None;
    }
    let programme_le = match texte(date) {
        None => None,
        Some(d) => {
            let jour = NaiveDate::parse_from_str(&d, "%Y-%m-%d")
                .or_else(|_| NaiveDate::parse_from_str(&d, "%d/%m/%Y"))
                .ok()?;
            Some(Utc.from_utc_datetime(&jour.and_hms_opt(7, 0, 0)?))
        }
    };
    Some(DemandeLotDto {
        nature_code: nature.to_string(),
        classe,
        niveau,
        eleve_ids: Vec::new(),
        programme_le,
    })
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
            let d = saisie()
                .ok_or_else(|| ent_web_api::ApiError::Invalide(SAISIE_INCOMPLETE.into()))?;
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
            let d = saisie()
                .ok_or_else(|| ent_web_api::ApiError::Invalide(SAISIE_INCOMPLETE.into()))?;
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
                <ChampTexte id="env-date" libelle="Date d'envoi (facultatif)" valeur=date aide="Année-mois-jour. Vide : tout de suite."/>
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
                        {format!("Envoyer à {} élève(s)", a.prets.len())}
                    </Bouton></p>
                })}
            })}
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun envoi" message="Les envois par lot apparaîtront ici."/> }.into_any(),
                Some(Ok(l)) => view! {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_saisie_exige_une_cible_et_date_a_sept_heures() {
        assert!(demande("eleve.certificat_scolarite", " ", "", "").is_none());
        let d = demande("eleve.certificat_scolarite", "5eB", "", "2027-09-01").unwrap();
        assert_eq!(d.classe.as_deref(), Some("5eB"));
        assert_eq!(
            d.programme_le.map(|x| x.to_rfc3339()),
            Some("2027-09-01T07:00:00+00:00".to_string())
        );
        assert!(demande("x", "", "5e", "demain").is_none());
        assert!(demande("x", "", "5e", "01/09/2027")
            .unwrap()
            .programme_le
            .is_some());
    }
}
