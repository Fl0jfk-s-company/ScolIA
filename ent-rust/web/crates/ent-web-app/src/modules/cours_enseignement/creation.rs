//! Ajout d'un cours : une classe ou un groupe de l'année, une matière (ou un libellé libre) et un horaire facultatif. Le serveur
//! refuse un doublon, une année close et une saisie sans matière ni libellé.

use ent_web_api::NouveauCours;
use ent_web_ui::{Bouton, ChampTexte, Dialogue, Selection, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

/// `classe:<id>` ou `groupe:<id>`, plus la matière, le libellé et les heures (« 1,5 » accepté).
pub fn composer(
    public: &str,
    matiere: &str,
    libelle: &str,
    heures: &str,
) -> Result<NouveauCours, &'static str> {
    let (nature, id) = public.split_once(':').unwrap_or_default();
    let id = id
        .parse::<Uuid>()
        .map_err(|_| "Choisissez la classe ou le groupe.")?;
    let matiere_id = matiere.parse::<Uuid>().ok();
    let libelle = Some(libelle.trim().to_string()).filter(|l| !l.is_empty());
    if matiere_id.is_none() && libelle.is_none() {
        return Err("Choisissez une matière ou saisissez un libellé.");
    }
    let heures_hebdo = match heures.trim().replace(',', ".").as_str() {
        "" => None,
        h => Some(
            h.parse::<f64>()
                .ok()
                .filter(|h| h.is_finite() && *h >= 0.0)
                .ok_or("Le nombre d'heures n'est pas valide.")?,
        ),
    };
    Ok(NouveauCours {
        classe_id: (nature == "classe").then_some(id),
        groupe_id: (nature == "groupe").then_some(id),
        matiere_id,
        libelle,
        heures_hebdo,
    })
}

#[component]
pub fn DialogueNouveauCours(
    ouvert: RwSignal<bool>,
    annee: RwSignal<String>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (public, matiere, libelle, heures) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let publics = LocalResource::new(move || {
        let (o, id) = (ouvert.get(), annee.get().parse::<Uuid>().ok());
        async move {
            let mut liste = vec![(String::new(), "Choisir…".to_string())];
            if let (true, Some(id)) = (o, id) {
                let client = session::client();
                for c in client
                    .classes_annee(id, aujourdhui())
                    .await
                    .unwrap_or_default()
                {
                    liste.push((format!("classe:{}", c.id), format!("Classe {}", c.code)));
                }
                for g in client.groupes_admin(Some(id)).await.unwrap_or_default() {
                    liste.push((format!("groupe:{}", g.id), format!("Groupe {}", g.code)));
                }
            }
            liste
        }
    });
    let matieres = LocalResource::new(move || {
        let o = ouvert.get();
        async move {
            let mut liste = vec![(String::new(), "Sans matière (libellé libre)".to_string())];
            if o {
                liste.extend(
                    session::client()
                        .matieres_structure(false)
                        .await
                        .unwrap_or_default()
                        .into_iter()
                        .map(|m| (m.id.to_string(), m.libelle)),
                );
            }
            liste
        }
    });
    // Le public dépend de l'année affichée : on l'efface quand elle change.
    Effect::new(move |_| {
        annee.track();
        public.set(String::new());
    });
    let creer = Callback::new(move |_| {
        match composer(
            &public.get_untracked(),
            &matiere.get_untracked(),
            &libelle.get_untracked(),
            &heures.get_untracked(),
        ) {
            Err(m) => ecriture.erreur.set(Some(m.to_string())),
            Ok(c) => {
                ouvert.set(false);
                ecriture.lancer(async move {
                    let r = session::client().creer_cours(&c).await?;
                    libelle.set(String::new());
                    heures.set(String::new());
                    Ok(format!(
                        "Cours « {} » ajouté. Posez maintenant son professeur.",
                        r.libelle
                    ))
                });
            }
        }
    });
    view! {
        <Dialogue ouvert=ouvert titre="Ajouter un cours" id="dlg-cours-nouveau">
            {move || view! { <Selection id="nco-public" libelle="Classe ou groupe" valeur=public options=publics.get().unwrap_or_default()/> }}
            {move || view! { <Selection id="nco-matiere" libelle="Matière" valeur=matiere options=matieres.get().unwrap_or_default()/> }}
            <ChampTexte id="nco-libelle" libelle="Libellé (celui de la matière si vide)" valeur=libelle/>
            <ChampTexte id="nco-heures" libelle="Heures par semaine (facultatif)" valeur=heures inputmode="decimal".to_string()/>
            <div class="ra-actions">
                <Bouton on_click=creer desactive=ecriture.en_cours>"Ajouter le cours"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
            </div>
        </Dialogue>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_seul_public_et_matiere_ou_libelle() {
        let id = Uuid::nil();
        let c = composer(&format!("groupe:{id}"), "", "Soutien", "1,5").unwrap();
        assert_eq!((c.classe_id, c.groupe_id), (None, Some(id)));
        assert_eq!(c.heures_hebdo, Some(1.5));
        assert!(composer("", "", "Soutien", "").is_err());
        assert!(composer(&format!("classe:{id}"), "", " ", "").is_err());
        assert!(composer(&format!("classe:{id}"), &id.to_string(), "", "x").is_err());
    }
}
