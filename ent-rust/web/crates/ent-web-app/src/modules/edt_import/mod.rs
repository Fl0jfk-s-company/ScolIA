//! Import de l'emploi du temps (tableau collé depuis le logiciel d'emploi du temps) :
//! `/web/edt/import`. Aperçu d'abord ; le serveur décide des droits, des classes, des professeurs
//! et des conflits.
//!
//! La même page dépose un fichier aSc Timetables ou FET (proposition à vérifier avant ajout) et
//! exporte la structure vers ces logiciels.

mod logiciels;

use ent_types::edt::{ImportEdtBody, ResultatImportEdtDto};
use ent_web_ui::{Bouton, EnTetePage, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

fn bilan(r: &ResultatImportEdtDto) -> String {
    format!(
        "{} ligne(s) lue(s), {} déjà en place, {} conflit(s).",
        r.lines, r.deja_presents, r.conflicts
    )
}

/// Créneaux que l'application ajouterait : rien tant qu'il reste un conflit.
fn a_ajouter(r: &ResultatImportEdtDto) -> usize {
    if r.dry_run && r.conflicts == 0 {
        r.lines.saturating_sub(r.deja_presents)
    } else {
        0
    }
}

#[component]
pub fn PageImportEdt() -> impl IntoView {
    let contenu = RwSignal::new(String::new());
    let resultat = RwSignal::new(None::<ResultatImportEdtDto>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    // Toute modification du tableau efface l'aperçu : on n'ajoute que ce qui a été montré.
    Effect::new(move |_| {
        contenu.track();
        resultat.set(None);
    });
    let lancer = move |dry_run: bool| {
        let corps = ImportEdtBody {
            csv: contenu.get_untracked(),
            dry_run,
            format: Some("pronote".to_string()),
        };
        ecriture.lancer(async move {
            let r = session::client().importer_edt(&corps).await?;
            let message = if r.dry_run {
                "Aperçu prêt : rien n'a encore été ajouté.".to_string()
            } else {
                format!("{} créneau(x) ajouté(s).", r.ok_count)
            };
            resultat.set(Some(r));
            Ok(message)
        });
    };
    view! {
        <Title text="Importer l'emploi du temps"/>
        <EnTetePage
            surtitre="Emploi du temps".to_string()
            titre="Importer l'emploi du temps".to_string()
            sous_titre="Collez une ligne par cours, séparée par des points-virgules : classe ; matière ; courriel du professeur ; jour ; début ; fin ; salle ; semaine (A, B ou vide).".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section">
            <ZoneTexte id="edt-imp-contenu" libelle="Tableau" valeur=contenu/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| lancer(true))>"Voir l'aperçu"</Bouton>
            {move || resultat.get().map(|r| a_ajouter(&r)).filter(|n| *n > 0).map(|n| view! {
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| lancer(false))>
                    {format!("Ajouter {n} créneau(x)")}
                </Bouton>
            })}
        </section>
        {move || resultat.get().map(|r| view! {
            <section class="classe-section" aria-labelledby="edt-imp-resultat">
                <h2 id="edt-imp-resultat">"Résultat"</h2>
                <p class="texte-attenue">{bilan(&r)}</p>
                {(r.conflicts > 0).then(|| view! {
                    <p>"Rien ne sera ajouté tant qu'il reste un conflit. Corrigez le fichier, ou supprimez le cours en place depuis l'emploi du temps."</p>
                })}
                <ul class="ui-liste">
                    {r.messages.into_iter().map(|m| view! {
                        <li class="ui-liste__element">
                            <div class="ui-liste__principal"><span class="ui-liste__detail">{m}</span></div>
                        </li>
                    }).collect_view()}
                </ul>
            </section>
        })}
        <logiciels::ImportLogiciel/>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rien_a_ajouter_tant_qu_il_reste_un_conflit() {
        let mut r = ResultatImportEdtDto {
            lines: 5,
            deja_presents: 2,
            dry_run: true,
            ..Default::default()
        };
        assert_eq!(a_ajouter(&r), 3);
        r.conflicts = 1;
        assert_eq!(a_ajouter(&r), 0);
    }
}
