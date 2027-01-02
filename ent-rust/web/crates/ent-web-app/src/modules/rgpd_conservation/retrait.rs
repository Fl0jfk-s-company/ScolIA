//! Dossiers gardés en retrait (conservation intermédiaire, RGP-275) et retour en usage courant (RGP-178). La liste n'est
//! chargée qu'à la demande : chaque consultation est tracée.

use ent_web_api::conservation_types::{IntermediaireDto, RendreReq};
use ent_web_ui::{Bouton, EtatVide, Squelette, Variante};
use leptos::prelude::*;

use super::commun::GesteAvecMotif;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_phrase;

/// Le nom de l'élève quand il est connu, sinon le genre d'objet et un repère.
pub fn nom_dossier(d: &IntermediaireDto) -> String {
    d.nom.clone().unwrap_or_else(|| {
        format!(
            "{} {}",
            d.objet_type.replace('_', " "),
            &d.objet_id.to_string()[..8]
        )
    })
}

#[component]
pub fn Retrait(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let ouvert = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let (o, _) = (ouvert.get(), version.get());
        async move {
            if o {
                session::client().rgpd_cons_intermediaire().await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    view! {
        <Show when=move || moteur.with(|m| m.a_etablissement("conservation.intermediaire.lire"))>
            <section class="classe-section" aria-labelledby="cons-retrait">
                <h2 id="cons-retrait">"Dossiers gardés en retrait"</h2>
                <p class="texte-attenue">"Chaque consultation de cette liste est enregistrée."</p>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>
                    "Afficher ou masquer"
                </Bouton>
                {move || ouvert.get().then(|| match liste.get() {
                    None | Some(Ok(None)) => view! { <Squelette lignes=3 libelle="Chargement des dossiers…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                    Some(Ok(Some(l))) if l.is_empty() => view! { <EtatVide titre="Aucun dossier en retrait"/> }.into_any(),
                    Some(Ok(Some(l))) => view! {
                        <ul class="ui-liste">
                            {l.into_iter().map(|d| view! { <Dossier d=d ecriture=ecriture/> }).collect_view()}
                        </ul>
                    }.into_any(),
                })}
            </section>
        </Show>
    }
}

#[component]
fn Dossier(d: IntermediaireDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let nom = nom_dossier(&d);
    let titre = format!("Remettre en usage courant : {nom}");
    let champ = format!("retrait-motif-{}-{}", d.categorie, d.objet_id);
    let detail = format!(
        "{}, en retrait depuis le {}",
        d.categorie_libelle,
        date_heure_phrase(d.depuis_le)
    );
    let cle = StoredValue::new((d.categorie, d.objet_type, d.objet_id));
    let rendre = Callback::new(move |motif: String| {
        let (categorie, objet_type, objet_id) = cle.get_value();
        let b = RendreReq {
            categorie,
            objet_type,
            objet_id,
            motif,
        };
        ecriture.lancer(async move {
            session::client().rgpd_cons_rendre(&b).await?;
            Ok("Dossier remis en usage courant.".to_string())
        });
    });
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{nom}</span>
                <span class="ui-liste__detail">{detail}</span>
                {move || moteur.with(|m| m.a_etablissement("conservation.intermediaire.rendre")).then(|| view! {
                    <GesteAvecMotif id=champ.clone() titre=titre.clone() ecriture=ecriture on_valider=rendre/>
                })}
            </div>
        </li>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_dossier_sans_nom_se_designe_par_son_genre() {
        let mut d = IntermediaireDto {
            categorie: "c".into(),
            categorie_libelle: "C".into(),
            objet_type: "compte_ancien".into(),
            objet_id: uuid::Uuid::nil(),
            nom: None,
            depuis_le: chrono::DateTime::<chrono::Utc>::default(),
        };
        assert_eq!(nom_dossier(&d), "compte ancien 00000000");
        d.nom = Some("Ana Diaz".into());
        assert_eq!(nom_dossier(&d), "Ana Diaz");
    }
}
