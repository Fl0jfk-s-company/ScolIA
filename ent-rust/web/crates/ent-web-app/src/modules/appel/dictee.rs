//! **Appel dicté** (socle 12, AS13) : on dit ou on tape « tous présents sauf Léa, Tom en retard de dix minutes », la feuille est
//! pré-remplie, et la personne valide l'appel comme d'habitude. Rien n'est enregistré par la dictée ; la phrase n'est pas conservée
//! et n'est envoyée à aucun modèle. Le bloc n'apparaît que si l'assistant est ouvert à la personne.

use ent_web_api::ia_types::PropositionAppelIaDto;
use ent_web_ui::{Alerte, Bouton, Niveau, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele_v2::{Choix, EleveV2};
use crate::modules::ia::absence::refus_lisible;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

/// Ce que la proposition change sur la feuille : rang de la ligne, état, minutes dites.
pub type Report = Vec<(usize, Choix, Option<i32>)>;

/// Reporte la proposition sur les lignes. `non_saisis` : lignes à marquer présentes quand « tous présents » a été dit et que rien
/// ne reste à départager.
pub fn report(p: &PropositionAppelIaDto, eleves: &[EleveV2], non_saisis: &[usize]) -> Report {
    let mut v: Report = p
        .marques
        .iter()
        .filter_map(|m| {
            let i = eleves.iter().position(|e| e.eleve_id == m.eleve_id)?;
            let choix = match m.etat.as_str() {
                "absent" => Choix::Absent,
                "retard" => Choix::Retard,
                _ => return None,
            };
            Some((i, choix, m.minutes))
        })
        .collect();
    if p.tous_presents && p.ambigus.is_empty() && !p.a_verifier && !p.hors_ia {
        let marques: Vec<usize> = v.iter().map(|x| x.0).collect();
        v.extend(
            non_saisis
                .iter()
                .filter(|i| !marques.contains(i))
                .map(|i| (*i, Choix::Present, None)),
        );
    }
    v
}

/// Ce qu'il reste à faire à la main, en phrases.
pub fn reste(p: &PropositionAppelIaDto) -> Vec<String> {
    let mut v: Vec<String> = p
        .ambigus
        .iter()
        .map(|a| format!("Qui ? {a} : pointez à la main."))
        .collect();
    if p.a_verifier {
        v.push("Une partie de la phrase n'est pas claire : relisez la feuille.".into());
    }
    if p.hors_ia {
        v.push("Certains élèves ne passent pas par l'assistant : pointez-les à la main.".into());
    }
    if p.refus.is_none() && p.marques.is_empty() && !p.tous_presents {
        v.push("Aucun élève de la feuille reconnu.".into());
    }
    v
}

#[component]
pub fn Dictee(
    appel_id: Uuid,
    /// Applique la proposition à la feuille et rend le nombre de lignes changées.
    on_proposition: Callback<PropositionAppelIaDto, usize>,
) -> impl IntoView {
    let ouvert = LocalResource::new(|| async { session::client().ia_etat().await });
    let phrase = RwSignal::new(String::new());
    let a_faire = RwSignal::new(Vec::<String>::new());
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let lire = move |_| {
        let t = phrase.get().trim().to_string();
        if t.is_empty() || t.chars().count() > 1000 {
            ecriture.erreur.set(Some(
                "Écrivez une phrase de 1 000 caractères au plus.".into(),
            ));
            return;
        }
        a_faire.set(Vec::new());
        ecriture.lancer(async move {
            session::client()
                .ia_dicter_appel(appel_id, t)
                .await
                .map_err(crate::modules::ia::modele::erreur_assistant)
                .map(|p| {
                    if let Some(r) = &p.refus {
                        a_faire.set(vec![refus_lisible(r).to_string()]);
                        return "Rien n'a été pointé.".to_string();
                    }
                    a_faire.set(reste(&p));
                    let n = on_proposition.run(p);
                    format!("{n} ligne(s) pré-remplie(s) : vérifiez, puis validez l'appel.")
                })
        });
    };
    view! {
        {move || ouvert.get().and_then(Result::ok).filter(|e| e.actif).map(|_| view! {
            <details class="classe-section ia-section">
                <summary>"Dicter l'appel"</summary>
                <RetourEcriture ecriture=ecriture/>
                <ZoneTexte id="appel-dictee".to_string() libelle="Phrase".to_string() valeur=phrase
                    aide="Par exemple : « Tous présents sauf Léa, Tom en retard de dix minutes ». Vous pouvez utiliser le micro du clavier. La phrase n'est envoyée à aucun modèle.".to_string()/>
                <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(lire)>
                    "Pré-remplir la feuille"
                </Bouton>
                {move || {
                    let l = a_faire.get();
                    (!l.is_empty()).then(|| view! {
                        <Alerte niveau=Niveau::Avertissement titre="À compléter à la main">
                            <ul>{l.into_iter().map(|x| view! { <li>{x}</li> }).collect_view()}</ul>
                        </Alerte>
                    })
                }}
            </details>
        })}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::appel::modele_v2::EtatLigne;
    use ent_web_api::ia_types::MarqueDicteeIaDto;

    fn eleve(n: u128) -> EleveV2 {
        EleveV2 {
            eleve_id: Uuid::from_u128(n),
            nom: n.to_string(),
            cle_recherche: n.to_string(),
            etat: EtatLigne::NonPointe,
            minutes: None,
            lieu: None,
            libelle_court: None,
            pre_remplie: false,
            version: 0,
            arrivee_vs_attendue: false,
        }
    }

    #[test]
    fn la_proposition_se_reporte_sans_deviner() {
        let eleves = [eleve(1), eleve(2), eleve(3)];
        let mut p = PropositionAppelIaDto {
            marques: vec![MarqueDicteeIaDto {
                eleve_id: Uuid::from_u128(2),
                nom: "x".into(),
                etat: "retard".into(),
                minutes: Some(10),
            }],
            tous_presents: true,
            ..Default::default()
        };
        assert_eq!(
            report(&p, &eleves, &[0, 1, 2]),
            vec![
                (1, Choix::Retard, Some(10)),
                (0, Choix::Present, None),
                (2, Choix::Present, None)
            ]
        );
        // Un nom à départager : personne n'est marqué présent d'office.
        p.ambigus = vec!["A ou B".into()];
        assert_eq!(report(&p, &eleves, &[0, 1, 2]).len(), 1);
        assert_eq!(reste(&p).len(), 1);
    }
}
