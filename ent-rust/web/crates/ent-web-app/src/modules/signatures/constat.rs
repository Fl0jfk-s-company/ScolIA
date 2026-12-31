//! Gestes de l'établissement sur un signataire qui ne signe pas en ligne (socle 7, lot D6) : constat au guichet, papier
//! déposé puis contrôlé, remplacement, et report de l'échéance. Le serveur décide de tout : droits, modes permis, états.

use ent_types::documents_signature::{
    ConstatGuichetDto, ControlerPapierDto, DeposerPapierDto, ProlongerCircuitDto,
    RemplacerSignataireDto, SignataireDto,
};
use ent_web_api::lien_papier_signataire;
use ent_web_ui::{Bouton, ChampTexte, Selection, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{constat_possible, identites_vues, papier_possible, remplacable};
use crate::modules::inscriptions::pieces::DepotPiece;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

#[component]
pub fn Constat(signataire: SignataireDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let ouvert = RwSignal::new(false);
    let s = StoredValue::new(signataire);
    let id = s.with_value(|s| s.id);
    let nom = s.with_value(|s| s.nom.clone());
    let possible = s.with_value(|s| {
        constat_possible(s) || papier_possible(s) || remplacable(s) || s.etat == "papier_depose"
    });
    let accessible = format!("Autres façons de signer pour {nom}");
    view! {
        {possible.then(|| view! {
            <Bouton variante=Variante::Discret libelle_accessible=accessible
                on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Guichet ou papier"</Bouton>
        })}
        {move || ouvert.get().then(|| {
            let s = s.get_value();
            let gere = moteur.get().a("documents.signatures.gerer");
            let constate = moteur.get().a("documents.signatures.constater");
            let a_controler = s.etat == "papier_depose";
            let remplace = gere && remplacable(&s);
            view! {
                <div class="pile">
                    {(constate && constat_possible(&s)).then(|| view! { <Guichet id=id ecriture=ecriture/> })}
                    {((gere || constate) && papier_possible(&s)).then(|| view! { <Papier id=id ecriture=ecriture/> })}
                    {(gere && a_controler).then(|| view! { <Controle id=id ecriture=ecriture/> })}
                    {remplace.then(|| view! { <Remplacer id=id ecriture=ecriture/> })}
                </div>
            }
        })}
    }
}

#[component]
fn Guichet(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let identite = RwSignal::new("carte_identite".to_string());
    let code = RwSignal::new(String::new());
    let defi = RwSignal::new(None::<(Uuid, String)>);
    let geste = Ecriture::nouveau(Callback::new(|_| ()));
    let options = identites_vues();
    let envoyer_code = move |_: ()| {
        geste.lancer(async move {
            let d = session::client().guichet_envoyer_code(id).await?;
            let masque = d.canal_masque.clone();
            defi.set(Some((d.defi_id, d.canal_masque)));
            Ok(format!("Code envoyé au {masque}."))
        });
    };
    let constater = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let d = ConstatGuichetDto {
            identite_vue: identite.get_untracked(),
            defi_id: defi.get_untracked().map(|(d, _)| d),
            code: Some(code.get_untracked()),
        };
        ecriture.lancer(async move {
            let r = session::client().guichet_constater(id, &d).await?;
            Ok(match r.avertissement {
                Some(a) => format!("Signature constatée ({a})."),
                None => "Signature constatée.".to_string(),
            })
        });
    };
    view! {
        <form class="ra-formulaire" on:submit=constater novalidate>
            <p class="texte-attenue">"La personne signe devant vous : vérifiez sa pièce d'identité. Avec le code reçu sur son téléphone, la preuve est plus forte."</p>
            <RetourEcriture ecriture=geste/>
            <Selection id=format!("sg-id-{id}") libelle="Pièce d'identité vue" valeur=identite options=options/>
            <Bouton variante=Variante::Secondaire en_cours=geste.en_cours on_click=Callback::new(envoyer_code)>"Envoyer un code sur son téléphone"</Bouton>
            {move || defi.get().map(|(_, masque)| view! {
                <ChampTexte id=format!("sg-gc-{id}") libelle=format!("Code reçu au {masque}") valeur=code inputmode="numeric"/>
            })}
            <Bouton soumettre=true en_cours=ecriture.en_cours>"Constater la signature"</Bouton>
        </form>
    }
}

#[component]
fn Papier(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let envoyer = Callback::new(
        move |corps: ent_types::inscriptions_pieces::DepotFichiersBody| {
            let Some(fichier) = corps.fichiers.into_iter().next() else {
                return;
            };
            ecriture.lancer(async move {
                session::client()
                    .papier_deposer(
                        id,
                        &DeposerPapierDto {
                            fichier_base64: fichier,
                        },
                    )
                    .await?;
                Ok("Papier déposé : il reste à le contrôler.".to_string())
            });
        },
    );
    view! {
        <DepotPiece champ=format!("sg-papier-{id}") libelle="papier signé (un seul fichier)".to_string()
            envoyer=envoyer en_cours=ecriture.en_cours/>
    }
}

#[component]
fn Controle(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let controler = move |valider: bool| {
        let d = ControlerPapierDto {
            valider,
            motif: (!valider).then(|| motif.get_untracked().trim().to_string()),
        };
        ecriture.lancer(async move {
            session::client().papier_controler(id, &d).await?;
            Ok(if d.valider {
                "Papier validé : la signature est acquise.".to_string()
            } else {
                "Papier refusé : un nouveau dépôt est attendu.".to_string()
            })
        });
    };
    view! {
        <a class="ui-btn ui-btn--secondaire" href=lien_papier_signataire(id) target="_blank" rel="noopener noreferrer">"Voir le papier déposé (nouvel onglet)"</a>
        <p class="texte-attenue">"Vérifiez que la signature est présente, les pages complètes et la version identique."</p>
        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| controler(true))>"Valider le papier"</Bouton>
        <ChampTexte id=format!("sg-pm-{id}") libelle="Motif du refus" valeur=motif/>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| controler(false))>"Refuser le papier"</Bouton>
    }
}

#[component]
fn Remplacer(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let agents =
        LocalResource::new(move || async move { session::client().signatures_agents().await });
    let agent = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let remplacer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(agent_id) = Uuid::parse_str(&agent.get_untracked()) else {
            ecriture
                .erreur
                .set(Some("Choisissez qui signe à sa place.".to_string()));
            return;
        };
        let d = RemplacerSignataireDto {
            agent_id,
            motif: motif.get_untracked().trim().to_string(),
        };
        ecriture.lancer(async move {
            session::client().signataire_remplacer(id, &d).await?;
            Ok("Signataire remplacé.".to_string())
        });
    };
    view! {
        <form class="ra-formulaire" on:submit=remplacer novalidate>
            {move || agents.get().and_then(Result::ok).map(|a| {
                let mut o = vec![(String::new(), "Choisir…".to_string())];
                o.extend(a.into_iter().map(|x| (x.agent_id.to_string(), x.nom)));
                view! { <Selection id=format!("sg-rp-{id}") libelle="Remplacer par" valeur=agent options=o/> }
            })}
            <ChampTexte id=format!("sg-rm-{id}") libelle="Motif du remplacement" valeur=motif/>
            <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>"Remplacer"</Bouton>
        </form>
    }
}

#[component]
pub fn Prolonger(circuit: Uuid, ecriture: Ecriture) -> impl IntoView {
    let echeance = RwSignal::new(String::new());
    let prolonger = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(date) =
            chrono::NaiveDate::parse_from_str(echeance.get_untracked().trim(), "%Y-%m-%d")
        else {
            ecriture
                .erreur
                .set(Some("Choisissez la nouvelle date limite.".to_string()));
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .circuit_prolonger(circuit, &ProlongerCircuitDto { echeance: date })
                .await?;
            Ok("Date limite repoussée.".to_string())
        });
    };
    view! {
        <form class="ra-formulaire" on:submit=prolonger novalidate>
            <ChampTexte id=format!("sg-pl-{circuit}") libelle="Repousser la date limite au" valeur=echeance genre="date"/>
            <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>"Repousser"</Bouton>
        </form>
    }
}
