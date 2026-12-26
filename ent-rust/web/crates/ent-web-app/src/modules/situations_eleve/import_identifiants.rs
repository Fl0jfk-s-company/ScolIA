//! Import d'identifiants (élèves et responsables) par fichier CSV (socle 4, lot A10) : coller, relire l'aperçu,
//! confirmer. Format de ScolIA ; le serveur refuse ligne par ligne ce qu'il ne doit pas écrire.

use ent_types::dossier_destinataires::{ApercuImportIdentifiantsDto, ImportIdentifiantsBody};
use ent_web_ui::{Bouton, Variante, ZoneTexte};
use leptos::prelude::*;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

#[component]
pub fn ImportIdentifiants() -> impl IntoView {
    let contenu = RwSignal::new(String::new());
    // Le fichier relu est gardé avec son aperçu : modifier le texte n'applique jamais autre chose.
    let apercu = RwSignal::new(None::<(String, ApercuImportIdentifiantsDto)>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));
    let relire = Callback::new(move |_| {
        let texte = contenu.get_untracked();
        apercu.set(None);
        ecriture.lancer(async move {
            let corps = ImportIdentifiantsBody {
                contenu: texte.clone(),
                empreinte: None,
            };
            let a = session::client().apercu_import_identifiants(&corps).await?;
            apercu.set(Some((texte, a)));
            Ok("Aperçu prêt : rien n'est encore écrit.".to_string())
        });
    });
    let appliquer = Callback::new(move |_| {
        let Some((texte, a)) = apercu.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            let corps = ImportIdentifiantsBody {
                contenu: texte,
                empreinte: Some(a.empreinte),
            };
            let r = session::client()
                .appliquer_import_identifiants(&corps)
                .await?;
            apercu.set(None);
            Ok(format!(
                "{} ajouté(s), {} remplacé(s), {} ligne(s) sans effet.",
                r.ajoutes, r.remplaces, r.ignorees
            ))
        });
    });
    view! {
        <details class="classe-section">
            <summary>"Importer des identifiants (tableur)"</summary>
            <ZoneTexte id="import-identifiants" libelle="Tableau CSV (point-virgule)" valeur=contenu
                aide="En-tête : type;id;nom;prenom;date_naissance;email;systeme;valeur. Type : eleve ou responsable."/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=relire>"Vérifier le fichier"</Bouton>
            <RetourEcriture ecriture=ecriture/>
            {move || apercu.get().map(|(_, a)| {
                let ecrit = a.a_ajouter + a.a_remplacer;
                view! {
                    <p role="status">{format!(
                        "{} à ajouter, {} à remplacer, {} déjà présent(s), {} en erreur.",
                        a.a_ajouter, a.a_remplacer, a.deja, a.erreurs
                    )}</p>
                    <table>
                        <caption class="ui-sr">"Aperçu de l'import, ligne par ligne"</caption>
                        <thead><tr>
                            <th scope="col">"Ligne"</th><th scope="col">"Qui"</th><th scope="col">"Système"</th>
                            <th scope="col">"Valeur"</th><th scope="col">"Effet"</th>
                        </tr></thead>
                        <tbody>
                            {a.lignes.into_iter().map(|l| {
                                let effet = match l.message {
                                    Some(m) => format!("{} : {m}", l.statut),
                                    None => l.statut,
                                };
                                view! { <tr><th scope="row">{l.ligne}</th><td>{l.cible}</td><td>{l.systeme}</td><td>{l.valeur}</td><td>{effet}</td></tr> }
                            }).collect_view()}
                        </tbody>
                    </table>
                    {(ecrit > 0).then(|| view! {
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=appliquer>
                            {format!("Confirmer et écrire {ecrit} ligne(s)")}
                        </Bouton>
                    })}
                }
            })}
        </details>
    }
}
