//! Une fiche : où elle en est, ce que l'acteur peut faire maintenant (décidé par le serveur), l'historique.

use chrono::NaiveDate;
use ent_types::orientation::{
    AppelDto, AvisSaisieDto, DepotSaisieDto, EntretienSaisieDto, FicheDto, PreuvePasskeyDto,
    RedoublementSaisieDto, RemiseSaisieDto, ReponsePapierDto, ReponseQuestionSaisieDto,
    TitulaireDecisionDto, VoeuSaisieDto, INFORMATION_ORIENTATION,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Confirmation, Niveau, Selection, Squelette, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::modele::{
    date_fr, facultatif, libelle_accord, libelle_avis, libelle_etape, libelle_etat_appel,
    libelle_statut, AVIS,
};
use super::piece::ChampPdf;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::{a_paris, date_heure_paris};
use crate::noyau::webauthn;

/// Nombre de vœux proposés à la saisie (au plus, et jamais plus que de destinations).
const VOEUX_MAX: usize = 3;

#[component]
pub fn Fiche(id: Uuid, on_retour: Callback<()>) -> impl IntoView {
    let fiche = LocalResource::new(move || async move { session::client().fdo_fiche(id).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| fiche.refetch()));
    view! {
        <Bouton variante=Variante::Discret on_click=on_retour>"← Retour à la liste"</Bouton>
        <RetourEcriture ecriture=ecriture/>
        {move || match fiche.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de la fiche…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiche.refetch())/> }.into_any(),
            Some(Ok(f)) => view! { <Contenu f=f ecriture=ecriture/> }.into_any(),
        }}
    }
}

fn telecharger(id: Uuid, sorte: &'static str, erreur: RwSignal<Option<String>>) {
    spawn_local(async move {
        match session::client().fdo_document(id, sorte).await {
            Ok(octets) => {
                if let Err(m) = enregistrer_telechargement(
                    &format!("{sorte}-orientation.pdf"),
                    "application/pdf",
                    &octets,
                ) {
                    erreur.set(Some(m));
                }
            }
            Err(e) => erreur.set(Some(message_echec(e))),
        }
    });
}

#[component]
fn Contenu(f: FicheDto, ecriture: Ecriture) -> impl IntoView {
    let id = f.id;
    let actions = f.actions.clone();
    let decision = f.decision.clone();
    let appel = f.appel.clone();
    view! {
        <section class="fgc-section" aria-labelledby="fdo-titre">
            <h2 id="fdo-titre" class="vs-section-titre">{f.eleve_nom.clone()} " · " {f.campagne.clone()}</h2>
            <p>
                {f.classe.clone().map(|c| format!("{c} · "))}
                <Badge libelle=libelle_statut(&f.statut) ton=TonEtat::Info/>
            </p>
            <p><strong>{f.prochaine_action.clone()}</strong></p>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| telecharger(id, "fiche", ecriture.erreur))>"Télécharger la fiche (PDF)"</Bouton>
                {decision.is_some().then(|| view! { <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| telecharger(id, "decision", ecriture.erreur))>"Notification de décision (PDF)"</Bouton> })}
                {appel.is_some().then(|| view! { <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| telecharger(id, "appel", ecriture.erreur))>"Dossier d'appel (PDF)"</Bouton> })}
            </div>
            <InformationDonnees/>
            <Calendrier f=f.clone()/>
            {actions.deposer.clone().map(|etape| if f.depots.iter().any(|d| d.etape == etape) {
                // Des vœux sont déjà là : on les montre d'abord, la nouvelle saisie se déplie.
                view! { <details><summary>"Remplacer les vœux enregistrés"</summary><Saisie f=f.clone() etape=etape ecriture=ecriture/></details> }.into_any()
            } else {
                view! { <Saisie f=f.clone() etape=etape ecriture=ecriture/> }.into_any()
            })}
            <Historique f=f.clone()/>
            {actions.confirmer.then(|| view! { <Confirmer id=id ecriture=ecriture/> })}
            {actions.resoudre_conflit.then(|| view! { <Resoudre id=id ecriture=ecriture/> })}
            {actions.avis_eleve.then(|| view! { <AvisEleve id=id initial=f.avis_eleve.clone() ecriture=ecriture/> })}
            {(!actions.avis_eleve).then(|| f.avis_eleve.clone().map(|a| view! { <p>"Avis de l'élève : " {a}</p> }))}
            <Conseil f=f.clone() ecriture=ecriture/>
            <Decision f=f.clone() ecriture=ecriture/>
            {appel.map(|a| view! { <Appel f=f.clone() a=a ecriture=ecriture/> })}
            {(actions.preparer_avis || actions.decider || actions.gerer).then(|| view! { <Entretiens f=f.clone() ecriture=ecriture/> })}
            {actions.gerer.then(|| view! { <Retrait id=id ecriture=ecriture/> })}
        </section>
    }
}

/// L'information des familles sur leurs données (RGPD art. 13), toujours à portée de la fiche.
#[component]
pub(super) fn InformationDonnees() -> impl IntoView {
    view! {
        <details>
            <summary>"Vos données personnelles"</summary>
            <p>{INFORMATION_ORIENTATION}</p>
        </details>
    }
}

#[component]
pub(super) fn Calendrier(f: FicheDto) -> impl IntoView {
    view! {
        <details>
            <summary>"Calendrier de la campagne"</summary>
            <table class="fgc-table">
                <caption class="ui-sr">"Calendrier de la campagne"</caption>
                <thead><tr><th scope="col">"Étape"</th><th scope="col">"Ouvre"</th><th scope="col">"Ferme"</th></tr></thead>
                <tbody>
                    {f.etapes.into_iter().map(|e| view! {
                        <tr>
                            <th scope="row">{libelle_etape(&e.nature)}</th>
                            <td>{date_fr(a_paris(e.ouvre_le).date())}</td>
                            <td>{date_fr(a_paris(e.ferme_le).date())}</td>
                        </tr>
                    }).collect_view()}
                </tbody>
            </table>
        </details>
    }
}

#[derive(Clone, Copy)]
struct VoeuEtat {
    destination: RwSignal<String>,
    etablissement: RwSignal<String>,
}

#[component]
fn Saisie(f: FicheDto, etape: String, ecriture: Ecriture) -> impl IntoView {
    let id = f.id;
    let n = f.destinations.len().min(VOEUX_MAX);
    let precedents = f.depots.last().map(|d| d.voeux.clone()).unwrap_or_default();
    let voeux: Vec<VoeuEtat> = (0..n)
        .map(|i| VoeuEtat {
            destination: RwSignal::new(
                precedents
                    .get(i)
                    .map(|v| v.destination_id.to_string())
                    .unwrap_or_default(),
            ),
            etablissement: RwSignal::new(
                precedents
                    .get(i)
                    .and_then(|v| v.etablissement_souhaite.clone())
                    .unwrap_or_default(),
            ),
        })
        .collect();
    // Une case par choix proposé et par vœu, un texte par question libre et par vœu.
    let mut cases: Vec<(usize, Uuid, Uuid, RwSignal<bool>)> = Vec::new();
    let mut textes: Vec<(usize, Uuid, RwSignal<String>)> = Vec::new();
    for i in 0..n {
        for q in &f.questions {
            if q.nature == "texte" {
                textes.push((i, q.id, RwSignal::new(String::new())));
            } else {
                for c in &q.choix {
                    cases.push((i, q.id, c.id, RwSignal::new(false)));
                }
            }
        }
    }
    let cases = StoredValue::new(cases);
    let textes = StoredValue::new(textes);
    let questions = StoredValue::new(f.questions.clone());
    let etats = StoredValue::new(voeux.clone());
    let commentaire = RwSignal::new(String::new());
    let signature = RwSignal::new(String::new());
    // La gestion saisit d'après un papier signé ; la famille signe avec son compte.
    let papier = f.actions.gerer;
    let piece = RwSignal::new(None::<String>);
    let remplacer = RwSignal::new(false);
    let manque = RwSignal::new(None::<String>);
    let options: Vec<(String, String)> =
        std::iter::once((String::new(), "— choisir —".to_string()))
            .chain(
                f.destinations
                    .iter()
                    .map(|d| (d.id.to_string(), d.libelle.clone())),
            )
            .collect();
    let etape2 = etape.clone();
    let envoyer = move |_| {
        let mut saisis = Vec::new();
        for (i, v) in etats.get_value().into_iter().enumerate() {
            let Ok(destination_id) = Uuid::parse_str(&v.destination.get_untracked()) else {
                continue;
            };
            let reponses = questions
                .get_value()
                .into_iter()
                .filter(|q| q.destination_id.is_none_or(|d| d == destination_id))
                .map(|q| ReponseQuestionSaisieDto {
                    question_id: q.id,
                    choix: cases
                        .get_value()
                        .into_iter()
                        .filter(|c| c.0 == i && c.1 == q.id && c.3.get_untracked())
                        .map(|c| c.2)
                        .collect(),
                    texte: textes
                        .get_value()
                        .into_iter()
                        .find(|t| t.0 == i && t.1 == q.id)
                        .and_then(|t| facultatif(&t.2.get_untracked())),
                })
                .filter(|r| !r.choix.is_empty() || r.texte.is_some())
                .collect();
            saisis.push(VoeuSaisieDto {
                destination_id,
                etablissement_souhaite: facultatif(&v.etablissement.get_untracked()),
                reponses,
            });
        }
        if saisis.is_empty() {
            manque.set(Some("Choisissez au moins un vœu.".into()));
            return;
        }
        let nom = signature.get_untracked().trim().to_string();
        if papier && (nom.is_empty() || piece.get_untracked().is_none()) {
            manque.set(Some(
                "Indiquez le signataire et joignez le formulaire signé.".into(),
            ));
            return;
        }
        manque.set(None);
        let saisie = DepotSaisieDto {
            etape: etape2.clone(),
            voeux: saisis,
            commentaire: facultatif(&commentaire.get_untracked()),
            signature: nom,
            piece: piece.get_untracked(),
            remplace_en_ligne: remplacer.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().fdo_deposer(id, &saisie).await?;
            Ok("Vœux enregistrés et signés.".to_string())
        });
    };
    view! {
        <section class="fgc-section">
            <h3 class="vs-sous-titre">{libelle_etape(&etape)}</h3>
            <p>"Classez vos vœux, du préféré au moins préféré. Un nouvel envoi remplace le précédent."</p>
            {voeux.into_iter().enumerate().map(|(i, v)| {
                view! {
                    <fieldset class="ui-champ">
                        <legend class="ui-champ__libelle">{format!("Vœu {}", i + 1)}</legend>
                        <Selection id=format!("fdo-v{i}") libelle="Orientation demandée" valeur=v.destination options=options.clone()/>
                        <ChampTexte id=format!("fdo-v{i}-etab") libelle="Établissement souhaité (facultatif)" valeur=v.etablissement/>
                        {move || {
                            let choisie = Uuid::parse_str(&v.destination.get()).ok();
                            questions.get_value().into_iter()
                                .filter(|q| choisie.is_some() && q.destination_id.is_none_or(|d| Some(d) == choisie))
                                .map(|q| {
                                    if q.nature == "texte" {
                                        let t = textes.get_value().into_iter().find(|t| t.0 == i && t.1 == q.id).map(|t| t.2);
                                        t.map(|t| view! { <ZoneTexte id=format!("fdo-v{i}-q{}", q.id) libelle=q.libelle.clone() valeur=t/> }.into_any())
                                    } else {
                                        Some(view! {
                                            <fieldset class="ui-champ">
                                                <legend class="ui-champ__libelle">{format!("{} ({} à {})", q.libelle, q.min_choix, q.max_choix)}</legend>
                                                {q.choix.iter().filter_map(|c| {
                                                    cases.get_value().into_iter().find(|x| x.0 == i && x.2 == c.id).map(|x| view! {
                                                        <Case id=format!("fdo-v{i}-c{}", c.id) libelle=c.libelle.clone() coche=x.3/>
                                                    })
                                                }).collect_view()}
                                            </fieldset>
                                        }.into_any())
                                    }
                                })
                                .collect_view()
                        }}
                    </fieldset>
                }
            }).collect_view()}
            <ZoneTexte id="fdo-commentaire" libelle="Commentaire (facultatif)" valeur=commentaire/>
            {if papier {
                view! {
                    <ChampTexte id="fdo-signature" libelle="Nom porté sur le formulaire" valeur=signature requis=true/>
                    <ChampPdf id="fdo-piece".to_string() libelle="Formulaire signé (PDF)" piece=piece/>
                    <Case id="fdo-remplacer" libelle="Remplacer des vœux déposés en ligne, après vérification" coche=remplacer/>
                }.into_any()
            } else {
                view! { <p>"L'envoi est signé avec l'identité de votre compte."</p> }.into_any()
            }}
            {move || manque.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Signer et envoyer"</Bouton>
            </div>
        </section>
    }
}

#[component]
pub(super) fn Historique(f: FicheDto) -> impl IntoView {
    (!f.depots.is_empty()).then(|| view! {
        <section class="fgc-section">
            <h3 class="vs-sous-titre">"Vœux enregistrés"</h3>
            {f.depots.into_iter().rev().map(|d| view! {
                <article>
                    <p>
                        <strong>{libelle_etape(&d.etape)}</strong> " · signé par " {d.signataire} " le " {date_heure_paris(d.depose_le)}
                        {d.papier.then_some(" (saisi d'après le formulaire papier)")}
                        " · " {libelle_accord(&d.etat_accord)}
                    </p>
                    <ol>
                        {d.voeux.into_iter().map(|v| view! {
                            <li>
                                {v.destination}
                                {v.etablissement_souhaite.map(|e| format!(" · {e}"))}
                                {(!v.reponses.is_empty()).then(|| view! { <ul>{v.reponses.into_iter().map(|r| view! { <li>{r}</li> }).collect_view()}</ul> })}
                            </li>
                        }).collect_view()}
                    </ol>
                    {d.commentaire.map(|c| view! { <p>"Commentaire : " {c}</p> })}
                    {d.contradictions.into_iter().map(|c| view! { <p>"Désaccord signalé : " {c}</p> }).collect_view()}
                    {d.resolution.map(|r| view! { <p>"Désaccord tranché : " {r}</p> })}
                </article>
            }).collect_view()}
        </section>
    })
}

#[component]
fn Confirmer(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    view! {
        <section class="fgc-section">
            <h3 class="vs-sous-titre">"Votre accord"</h3>
            <p>"L'autre responsable a déposé ces vœux. Confirmez-les, ou signalez votre désaccord."</p>
            <ZoneTexte id="fdo-desaccord" libelle="Motif en cas de désaccord" valeur=motif/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().fdo_confirmer(id, true, None).await?;
                        Ok("Vœux confirmés.".to_string())
                    });
                })>"Je confirme"</Bouton>
                <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let m = facultatif(&motif.get_untracked());
                    ecriture.lancer(async move {
                        session::client().fdo_confirmer(id, false, m).await?;
                        Ok("Désaccord transmis à l'établissement.".to_string())
                    });
                })>"Je ne suis pas d'accord"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Resoudre(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let envoyer = move |resolution: &'static str| {
        let m = motif.get_untracked().trim().to_string();
        ecriture.lancer(async move {
            session::client().fdo_resoudre(id, resolution, &m).await?;
            Ok("Désaccord tranché.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Trancher un désaccord ou une attente entre responsables"</summary>
            <ZoneTexte id="fdo-resolution" libelle="Motif (obligatoire)" valeur=motif/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| envoyer("maintien_famille"))>"Maintenir la demande déposée"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| envoyer("avis_conseil"))>"S'en remettre à l'avis du conseil"</Bouton>
            </div>
        </details>
    }
}

#[component]
fn AvisEleve(id: Uuid, initial: Option<String>, ecriture: Ecriture) -> impl IntoView {
    let texte = RwSignal::new(initial.unwrap_or_default());
    view! {
        <section class="fgc-section">
            <ZoneTexte id="fdo-avis-eleve" libelle="Ce que tu souhaites, toi (facultatif)" valeur=texte/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let t = texte.get_untracked().trim().to_string();
                    ecriture.lancer(async move {
                        session::client().fdo_avis_eleve(id, &t).await?;
                        Ok("Avis enregistré.".to_string())
                    });
                })>"Enregistrer mon avis"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Conseil(f: FicheDto, ecriture: Ecriture) -> impl IntoView {
    let id = f.id;
    let campagne = f.campagne_id;
    let preparer = f.actions.preparer_avis;
    let publier = f.actions.publier_avis;
    let avis = f.avis.clone();
    let destinations = f.destinations.clone();
    // Le moment préparé et pas encore communiqué reste choisi après chaque enregistrement.
    let initial = avis
        .iter()
        .rev()
        .find(|a| !a.publie)
        .map(|a| a.moment.clone())
        .unwrap_or_else(|| {
            if avis.iter().any(|a| a.moment == "provisoire") {
                "proposition".to_string()
            } else {
                "provisoire".to_string()
            }
        });
    let a_communiquer = avis.iter().any(|a| !a.publie);
    let moment = RwSignal::new(initial);
    let lignes: Vec<(Uuid, String, RwSignal<String>, RwSignal<String>)> = destinations
        .iter()
        .map(|d| {
            (
                d.id,
                d.libelle.clone(),
                RwSignal::new(String::new()),
                RwSignal::new(String::new()),
            )
        })
        .collect();
    let etats = StoredValue::new(lignes.clone());
    // La saisie reprend ce qui est déjà enregistré pour le moment choisi.
    let saisis = StoredValue::new(avis.clone());
    Effect::new(move |_| {
        let m = moment.get();
        for (d, _, a, motif) in etats.get_value() {
            let deja = saisis.with_value(|l| {
                l.iter()
                    .find(|x| x.moment == m && x.destination_id == d)
                    .map(|x| (x.avis.clone(), x.motif.clone().unwrap_or_default()))
            });
            let (av, mo) = deja.unwrap_or_default();
            a.set(av);
            motif.set(mo);
        }
    });
    let mut choix = vec![(String::new(), "— sans avis —".to_string())];
    choix.extend(
        AVIS.iter()
            .map(|a| (a.to_string(), libelle_avis(a).to_string())),
    );
    view! {
        <section class="fgc-section">
            <h3 class="vs-sous-titre">"Avis du conseil de classe"</h3>
            {if avis.is_empty() {
                view! { <p>"Aucun avis communiqué pour le moment."</p> }.into_any()
            } else {
                view! {
                    <table class="fgc-table">
                        <caption class="ui-sr">"Avis du conseil de classe"</caption>
                        <thead><tr><th scope="col">"Moment"</th><th scope="col">"Orientation"</th><th scope="col">"Avis"</th><th scope="col">"Précisions"</th></tr></thead>
                        <tbody>
                            {avis.into_iter().map(|a| view! {
                                <tr>
                                    <td>{if a.moment == "provisoire" { "Avis provisoire" } else { "Proposition" }}{(!a.publie).then_some(" (non communiqué)")}</td>
                                    <th scope="row">{a.destination}</th>
                                    <td>{libelle_avis(&a.avis)}</td>
                                    <td>{[a.options, a.motif].into_iter().flatten().collect::<Vec<_>>().join(" · ")}</td>
                                </tr>
                            }).collect_view()}
                        </tbody>
                    </table>
                }.into_any()
            }}
            {preparer.then(|| view! {
                <details open=a_communiquer>
                    <summary>"Préparer l'avis"</summary>
                    <Selection id="fdo-moment" libelle="Moment" valeur=moment options=vec![("provisoire".into(), "Avis provisoire".into()), ("proposition".into(), "Proposition".into())]/>
                    {lignes.into_iter().map(|(d, l, a, m)| view! {
                        <fieldset class="ui-champ">
                            <legend class="ui-champ__libelle">{l}</legend>
                            <Selection id=format!("fdo-avis-{d}") libelle="Avis" valeur=a options=choix.clone()/>
                            <ChampTexte id=format!("fdo-motif-{d}") libelle="Motif (obligatoire si réservé ou défavorable)" valeur=m/>
                        </fieldset>
                    }).collect_view()}
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let saisie: Vec<AvisSaisieDto> = etats.get_value().into_iter()
                                .filter(|x| !x.2.get_untracked().is_empty())
                                .map(|x| AvisSaisieDto { destination_id: x.0, avis: x.2.get_untracked(), options: None, motif: facultatif(&x.3.get_untracked()) })
                                .collect();
                            let mo = moment.get_untracked();
                            ecriture.lancer(async move {
                                session::client().fdo_avis_preparer(id, &mo, &saisie).await?;
                                Ok("Avis enregistré, pas encore communiqué à la famille.".to_string())
                            });
                        })>"Enregistrer l'avis"</Bouton>
                        {publier.then(|| view! {
                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                let mo = moment.get_untracked();
                                ecriture.lancer(async move {
                                    let n = session::client().fdo_avis_publier(campagne, &mo, Some(id)).await?;
                                    Ok(format!("Avis communiqué ({n})."))
                                });
                            })>"Communiquer l'avis à la famille"</Bouton>
                        })}
                    </div>
                </details>
            })}
        </section>
    }
}

/// Nouvelle identification par passkey avant le geste (§28 C), si la campagne l'exige.
async fn preuve_passkey(
    exigee: bool,
    id: Uuid,
    geste: &str,
) -> Result<Option<PreuvePasskeyDto>, ApiError> {
    if !exigee {
        return Ok(None);
    }
    let defi = session::client().fdo_defi(id, geste).await?;
    let credential = webauthn::signer_defi(&defi.options)
        .await
        .map_err(ApiError::Invalide)?;
    Ok(Some(PreuvePasskeyDto {
        defi_id: defi.defi_id,
        credential,
    }))
}

#[component]
pub(super) fn Decision(f: FicheDto, ecriture: Ecriture) -> impl IntoView {
    let id = f.id;
    let repondre = f.actions.repondre_decision;
    let exigee = f.actions.preuve_passkey;
    let constater = f.actions.constater;
    let gerer = f.actions.gerer;
    let decider = f.actions.decider;
    let motif = RwSignal::new(String::new());
    let destination = RwSignal::new(String::new());
    let motivation = RwSignal::new(String::new());
    let avenant = RwSignal::new(String::new());
    let options: Vec<(String, String)> =
        std::iter::once((String::new(), "— choisir —".to_string()))
            .chain(
                f.destinations
                    .iter()
                    .map(|d| (d.id.to_string(), d.libelle.clone())),
            )
            .collect();
    let existe = f.decision.is_some();
    // Une fois le dossier transmis à la commission, plus de remise ni de réponse sur papier.
    let affaire_partie = f.appel.as_ref().is_some_and(|a| a.etat != "ouvert");
    let (accompagnement, accord_dasen) = (f.accompagnement.clone(), f.accord_dasen);
    view! {
        {f.decision.map(|d| {
            let non_notifies: Vec<String> = d.titulaires.iter().filter(|t| t.notifie_le.is_none()).map(|t| t.nom.clone()).collect();
            view! {
            <section class="fgc-section">
                <h3 class="vs-sous-titre">"Décision d'orientation"</h3>
                <p><strong>{d.destination}</strong> " · le " {date_heure_paris(d.decide_le)}</p>
                {d.motivation.map(|m| view! { <p>"Motivation : " {m}</p> })}
                {d.signature.map(|s| view! { <p>"Signé : " {s}</p> })}
                {f.accompagnement.clone().map(|a| view! { <p>"Accompagnement prévu en cas de redoublement : " {a}</p> })}
                {d.motif_avenant.map(|m| view! { <p>"Avenant : " {m}</p> })}
                {d.ma_limite.map(|l| view! { <p>"Votre réponse est attendue avant le " {date_fr(l)} "."</p> })}
                {d.ma_reponse.map(|r| view! { <p>{if r == "accepte" { "Vous avez accepté la décision." } else { "Vous avez refusé la décision." }}</p> })}
                {d.reponse.map(|r| view! {
                    <p>
                        {match r.as_str() {
                            "accepte" => "Décision acceptée.",
                            "constatee" => "Décision définitive : la direction a constaté l'absence de réponse.",
                            _ => "Décision refusée.",
                        }}
                        {d.reponse_motif.map(|m| format!(" Motif : {m}"))}
                    </p>
                })}
                {(!d.titulaires.is_empty()).then(|| view! { <Titulaires id=id titulaires=d.titulaires gerer={gerer && !affaire_partie} ecriture=ecriture/> })}
                {constater.then(|| view! { <Constat id=id non_notifies=non_notifies ecriture=ecriture/> })}
                {repondre.then(|| view! {
                    <ZoneTexte id="fdo-refus" libelle="Motif en cas de refus (ouvre l'appel)" valeur=motif/>
                    <p>"Refuser la décision ouvre un appel devant la commission."</p>
                    {exigee.then(|| view! { <p>"Votre passkey vous sera demandée pour confirmer."</p> })}
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                let p = preuve_passkey(exigee, id, "accepter").await?;
                                session::client().fdo_repondre(id, true, None, p).await?;
                                Ok("Décision acceptée.".to_string())
                            });
                        })>"J'accepte la décision"</Bouton>
                        <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let m = facultatif(&motif.get_untracked());
                            ecriture.lancer(async move {
                                let p = preuve_passkey(exigee, id, "contester").await?;
                                session::client().fdo_repondre(id, false, m, p).await?;
                                Ok("Refus enregistré, l'appel est ouvert.".to_string())
                            });
                        })>"Je refuse et je fais appel"</Bouton>
                    </div>
                })}
            </section>
        }})}
        {decider.then(|| view! { <Redoublement id=id initial=accompagnement accord=accord_dasen ecriture=ecriture/> })}
        {decider.then(|| view! {
            <details>
                <summary>{if existe { "Rectifier la décision" } else { "Rendre la décision" }}</summary>
                <Selection id="fdo-dec" libelle="Orientation décidée" valeur=destination options=options/>
                <ZoneTexte id="fdo-dec-motif" libelle="Motivation (obligatoire si la décision n'est pas conforme aux vœux)" valeur=motivation/>
                {existe.then(|| view! { <ZoneTexte id="fdo-dec-avenant" libelle="Motif de la rectification" valeur=avenant/> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let Ok(d) = Uuid::parse_str(&destination.get_untracked()) else { return };
                        let (m, a) = (facultatif(&motivation.get_untracked()), facultatif(&avenant.get_untracked()));
                        ecriture.lancer(async move {
                            session::client().fdo_decider(id, d, m, a).await?;
                            Ok("Décision notifiée à la famille.".to_string())
                        });
                    })>"Notifier la décision"</Bouton>
                </div>
            </details>
        })}
    }
}

/// Le dossier exigé avant de décider un redoublement ; le serveur vérifie aussi le dialogue et l'avis du conseil.
#[component]
fn Redoublement(
    id: Uuid,
    initial: Option<String>,
    accord: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let texte = RwSignal::new(initial.unwrap_or_default());
    let piece = RwSignal::new(None::<String>);
    let deja = RwSignal::new(String::new());
    let verification = RwSignal::new(String::new());
    let choix: Vec<(String, String)> = [
        ("", "Déjà indiqué par l'historique, ou hors collège"),
        ("non", "Non, il n'a jamais redoublé"),
        ("oui", "Oui, il a déjà redoublé"),
    ]
    .map(|(c, l)| (c.to_string(), l.to_string()))
    .to_vec();
    view! {
        <details>
            <summary>"Redoublement : dossier à compléter avant de le décider"</summary>
            <p>"Il faut aussi un entretien tracé avec l'élève et ses responsables, et un avis du conseil publié."</p>
            <ZoneTexte id="fdo-red" libelle="Dispositif d'accompagnement prévu" valeur=texte/>
            <Selection id="fdo-red-deja" libelle="Au collège, a-t-il déjà redoublé ?" valeur=deja options=choix/>
            <ChampTexte id="fdo-red-verif" libelle="Comment l'avez-vous vérifié ?" valeur=verification/>
            {accord.then(|| view! { <p>"L'accord du DASEN est au dossier."</p> })}
            <ChampPdf id="fdo-red-dasen".to_string() libelle="Accord du DASEN (second redoublement au collège)" piece=piece/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let s = RedoublementSaisieDto {
                        accompagnement: texte.get_untracked(),
                        accord_dasen: piece.get_untracked(),
                        deja_redouble: match deja.get_untracked().as_str() {
                            "oui" => Some(true),
                            "non" => Some(false),
                            _ => None,
                        },
                        verification: facultatif(&verification.get_untracked()),
                    };
                    ecriture.lancer(async move {
                        session::client().fdo_redoublement(id, &s).await?;
                        Ok("Dossier de redoublement enregistré.".to_string())
                    });
                })>"Enregistrer le dossier"</Bouton>
            </div>
        </details>
    }
}

/// Chaque responsable : notification, date limite, réponse ; la gestion y ajoute la remise en main propre et le papier.
#[component]
fn Titulaires(
    id: Uuid,
    titulaires: Vec<TitulaireDecisionDto>,
    gerer: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    view! {
        <ul class="fgc-liste">
            {titulaires.into_iter().map(|t| {
                let piece = RwSignal::new(None::<String>);
                let motif = RwSignal::new(String::new());
                let tid = t.id;
                let notifie = t.notifie_le.is_some();
                let repondu = t.reponse.is_some();
                let refuse = t.reponse.as_deref() == Some("refuse");
                let repondre = move |accepte: bool| {
                    let Some(p) = piece.get_untracked() else {
                        ecriture.erreur.set(Some("Joignez la réponse signée (PDF).".into()));
                        return;
                    };
                    let s = ReponsePapierDto { titulaire: tid, accepte, motif: facultatif(&motif.get_untracked()), piece: p };
                    ecriture.lancer(async move {
                        session::client().fdo_reponse_papier(id, &s).await?;
                        Ok("Réponse sur papier enregistrée.".to_string())
                    });
                };
                view! {
                    <li>
                        <strong>{t.nom}</strong>
                        {(!t.a_un_compte).then_some(" (sans compte)")}
                        " · " {t.date_limite.map(|d| format!("notifié, réponse avant le {}", date_fr(d))).unwrap_or_else(|| "pas encore notifié".into())}
                        {t.reponse.map(|r| if r == "accepte" { " · a accepté" } else { " · a refusé" })}
                        {(gerer && refuse).then(|| view! {
                            <details>
                                <summary>"Retrait de son appel, reçu sur papier"</summary>
                                <ChampPdf id=format!("fdo-t-r-{tid}") libelle="Retrait signé (PDF)" piece=piece/>
                                <div class="fgc-actions">
                                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| repondre(true))>"Retire son appel"</Bouton>
                                </div>
                            </details>
                        })}
                        {(gerer && !repondu).then(|| view! {
                            <details>
                                <summary>"Remise en main propre ou réponse sur papier"</summary>
                                <ChampPdf id=format!("fdo-t-{tid}") libelle="Document signé (PDF)" piece=piece/>
                                <ZoneTexte id=format!("fdo-t-m-{tid}") libelle="Motif en cas de refus" valeur=motif/>
                                <div class="fgc-actions">
                                    {(!notifie).then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            let Some(p) = piece.get_untracked() else {
                                                ecriture.erreur.set(Some("Joignez l'émargement (PDF).".into()));
                                                return;
                                            };
                                            let s = RemiseSaisieDto { titulaire: tid, piece: p };
                                            ecriture.lancer(async move {
                                                session::client().fdo_remise(id, &s).await?;
                                                Ok("Remise en main propre enregistrée.".to_string())
                                            });
                                        })>"Décision remise en main propre"</Bouton>
                                    })}
                                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| repondre(true))>"Accepte, sur papier"</Bouton>
                                    <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(move |_| repondre(false))>"Refuse, sur papier"</Bouton>
                                </div>
                            </details>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn Constat(id: Uuid, non_notifies: Vec<String>, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    view! {
        <details>
            <summary>"Constater l'absence de réponse"</summary>
            <p>"Les délais sont passés sans réponse. Rien n'est acquis sans votre constat."</p>
            {(!non_notifies.is_empty()).then(|| view! { <p><strong>"Pas encore notifié : "{non_notifies.join(", ")}"."</strong></p> })}
            <ZoneTexte id="fdo-constat" libelle="Motif (obligatoire)" valeur=motif/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let m = motif.get_untracked().trim().to_string();
                    ecriture.lancer(async move {
                        session::client().fdo_constater(id, &m).await?;
                        Ok("Absence de réponse constatée.".to_string())
                    });
                })>"Constater"</Bouton>
            </div>
        </details>
    }
}

#[component]
fn Appel(f: FicheDto, a: AppelDto, ecriture: Ecriture) -> impl IntoView {
    let id = f.id;
    let conduire = f.actions.conduire_appel;
    let juger = f.actions.juger_appel;
    let confirme_jugement = RwSignal::new(false);
    let retirer = f.actions.retirer_appel;
    let exigee = f.actions.preuve_passkey;
    let commission = RwSignal::new(a.commission.clone().unwrap_or_default());
    let jour = RwSignal::new(a.commission_le.map(|d| d.to_string()).unwrap_or_default());
    let piece = RwSignal::new(String::new());
    let destination = RwSignal::new(String::new());
    let observations = RwSignal::new(String::new());
    let options: Vec<(String, String)> = [
        (String::new(), "Choisir…".to_string()),
        ("maintien".to_string(), "Maintenir la décision".to_string()),
    ]
    .into_iter()
    .chain(
        f.destinations
            .iter()
            .map(|d| (d.id.to_string(), format!("Réformer : {}", d.libelle))),
    )
    .collect();
    let ouvert = !matches!(a.etat.as_str(), "decide" | "retire" | "clos");
    let juge = a.etat == "decide";
    let demander_maintien = f.actions.demander_maintien;
    let maintien_demande = a.maintien_demande_le;
    let maintien_accorde = a.maintien_accorde_le;
    let membres = a.membres.clone();
    let membre_nom = RwSignal::new(String::new());
    let membre_qualite = RwSignal::new(String::new());
    let membre_courriel = RwSignal::new(String::new());
    let pieces = a.pieces.clone();
    view! {
        <section class="fgc-section">
            <h3 class="vs-sous-titre">"Appel"</h3>
            <p><Badge libelle=libelle_etat_appel(&a.etat) ton=TonEtat::Avertissement/> " · appel demandé le " {date_heure_paris(a.demande_le)}</p>
            {(!a.motif_famille.is_empty()).then(|| view! { <p>"Motif de la famille : " {a.motif_famille}</p> })}
            <p>{f.procedure_appel.clone()}</p>
            {a.commission.map(|c| view! { <p>"Commission : " {c} {a.commission_le.map(|d| format!(" le {}", date_fr(d)))}</p> })}
            {a.issue.map(|i| view! { <p>"Issue : " {if i == "reformation" { "décision réformée" } else { "décision maintenue" }} {a.destination.map(|d| format!(" ({d})"))}</p> })}
            {a.observations.map(|o| view! { <p>"Observations : " {o}</p> })}
            {(!pieces.is_empty()).then(|| view! {
                <ul>
                    {pieces.into_iter().map(|p| {
                        let pid = p.id;
                        let recue = p.recue_le;
                        let sous_pli = p.sous_pli;
                        view! {
                            <li>
                                {p.libelle} " : " {recue.map(|d| format!("reçue le {}", date_fr(d))).unwrap_or_else(|| "attendue".into())}
                                {sous_pli.then_some(", sous pli (santé)")}
                                {(conduire && ouvert).then(|| view! {
                                    " " <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().fdo_piece_sous_pli(id, pid, !sous_pli).await?;
                                            Ok("Pièce mise à jour.".to_string())
                                        });
                                    })>{if sous_pli { "Joindre au dossier" } else { "Santé : sous pli" }}</Bouton>
                                })}
                                {(conduire && ouvert && recue.is_none()).then(|| view! {
                                    " " <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().fdo_appel_dossier(id, None, None, None, Some(pid)).await?;
                                            Ok("Pièce reçue.".to_string())
                                        });
                                    })>"Marquer reçue"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
            {(!membres.is_empty()).then(|| view! {
                <p>"Membres de la commission :"</p>
                <ul>
                    {membres.into_iter().map(|m| {
                        let mid = m.id;
                        let a_un_courriel = m.courriel.is_some();
                        let envoye = m.envoye_le.map(|d| format!(" · accès envoyé le {}, {} consultation(s)", date_heure_paris(d), m.consultations));
                        view! {
                            <li>
                                {m.nom} " (" {m.qualite} ")" {envoye}
                                {(conduire && a_un_courriel).then(|| view! {
                                    " " <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().fdo_commission_envoyer(id, mid).await?;
                                            Ok("Lien envoyé au membre.".to_string())
                                        });
                                    })>"Envoyer l'accès au dossier"</Bouton>
                                })}
                                {(conduire && ouvert).then(|| view! {
                                    " " <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().fdo_commission_retirer(id, mid).await?;
                                            Ok("Membre retiré.".to_string())
                                        });
                                    })>"Retirer"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
            {maintien_demande.map(|d| view! { <p>"Maintien dans la classe d'origine demandé le " {date_heure_paris(d)}</p> })}
            {maintien_accorde.map(|d| view! { <p>"Maintien enregistré le " {date_heure_paris(d)}</p> })}
            {demander_maintien.then(|| view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().fdo_maintien(id, false).await?;
                            Ok("Demande de maintien envoyée à l'établissement.".to_string())
                        });
                    })>"Demander le maintien dans la classe actuelle"</Bouton>
                </div>
            })}
            {(juger && maintien_demande.is_some() && maintien_accorde.is_none()).then(|| view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().fdo_maintien(id, true).await?;
                            Ok("Maintien enregistré : la famille est prévenue.".to_string())
                        });
                    })>"Enregistrer le maintien"</Bouton>
                </div>
            })}
            {(juger && juge).then(|| view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().fdo_appel_passer(id, "clore").await?;
                            Ok("Appel clos.".to_string())
                        });
                    })>"Clore l'appel"</Bouton>
                </div>
            })}
            {retirer.then(|| view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            let p = preuve_passkey(exigee, id, "retirer").await?;
                            session::client().fdo_appel_retirer(id, p).await?;
                            Ok("Appel retiré.".to_string())
                        });
                    })>"Retirer mon appel"</Bouton>
                </div>
            })}
            {(conduire && ouvert).then(|| view! {
                <details>
                    <summary>"Conduire l'appel"</summary>
                    <ChampTexte id="fdo-com" libelle="Commission" valeur=commission/>
                    <ChampTexte id="fdo-com-le" libelle="Date de la commission" valeur=jour genre="date"/>
                    <ChampTexte id="fdo-piece" libelle="Pièce à demander (facultatif)" valeur=piece/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let c = facultatif(&commission.get_untracked());
                            let j = NaiveDate::parse_from_str(&jour.get_untracked(), "%Y-%m-%d").ok();
                            let p = facultatif(&piece.get_untracked());
                            ecriture.lancer(async move {
                                session::client().fdo_appel_dossier(id, c, j, p, None).await?;
                                Ok("Dossier mis à jour.".to_string())
                            });
                        })>"Mettre à jour le dossier"</Bouton>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().fdo_appel_passer(id, "transmettre").await?;
                                Ok("Dossier transmis à la commission.".to_string())
                            });
                        })>"Transmettre à la commission"</Bouton>
                    </div>
                    <ChampTexte id="fdo-membre" libelle="Membre de la commission" valeur=membre_nom/>
                    <ChampTexte id="fdo-membre-q" libelle="Qualité du membre" valeur=membre_qualite/>
                    <ChampTexte id="fdo-membre-mail" libelle="Adresse du membre (accès au dossier jusqu'à 7 jours après la séance)" valeur=membre_courriel genre="email"/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let c = facultatif(&membre_courriel.get_untracked());
                            let n = membre_nom.get_untracked();
                            let q = membre_qualite.get_untracked();
                            ecriture.lancer(async move {
                                session::client().fdo_commission_ajouter(id, n.trim(), q.trim(), c).await?;
                                Ok("Membre ajouté.".to_string())
                            });
                        })>"Ajouter le membre"</Bouton>
                    </div>
                </details>
            })}
            {(juger && ouvert).then(|| view! {
                <details>
                    <summary>"Enregistrer la décision de la commission"</summary>
                    <Selection id="fdo-jug" libelle="Décision de la commission" valeur=destination options=options.clone()/>
                    <ZoneTexte id="fdo-obs" libelle="Observations" valeur=observations/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            if destination.get_untracked().is_empty() {
                                ecriture.erreur.set(Some("Choisissez la décision de la commission.".to_string()));
                            } else {
                                confirme_jugement.set(true);
                            }
                        })>"Enregistrer la décision d'appel"</Bouton>
                    </div>
                    <Confirmation
                        ouvert=confirme_jugement
                        id="fdo-jug-conf"
                        titre="Enregistrer la décision d'appel ?"
                        message="La décision devient définitive et la famille est prévenue tout de suite."
                        libelle_confirmer="Enregistrer et prévenir"
                        on_confirmer=Callback::new(move |_| {
                            let d = Uuid::parse_str(&destination.get_untracked()).ok();
                            let o = facultatif(&observations.get_untracked());
                            ecriture.lancer(async move {
                                session::client().fdo_appel_decider(id, d, o).await?;
                                Ok("Décision d'appel enregistrée et notifiée.".to_string())
                            });
                        })
                    />
                </details>
            })}
        </section>
    }
}

#[component]
fn Entretiens(f: FicheDto, ecriture: Ecriture) -> impl IntoView {
    let id = f.id;
    let jour = RwSignal::new(String::new());
    let participants = RwSignal::new(String::new());
    let compte_rendu = RwSignal::new(String::new());
    view! {
        <details>
            <summary>"Entretiens (équipe uniquement)"</summary>
            {f.entretiens.into_iter().map(|e| view! {
                <p><strong>{date_fr(e.tenu_le)}</strong> " avec " {e.participants} " : " {e.compte_rendu}</p>
            }).collect_view()}
            <ChampTexte id="fdo-ent-jour" libelle="Date" valeur=jour genre="date"/>
            <ChampTexte id="fdo-ent-qui" libelle="Participants" valeur=participants/>
            <ZoneTexte id="fdo-ent-cr" libelle="Compte rendu" valeur=compte_rendu/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Ok(tenu_le) = NaiveDate::parse_from_str(&jour.get_untracked(), "%Y-%m-%d") else { return };
                    let e = EntretienSaisieDto {
                        tenu_le,
                        participants: participants.get_untracked().trim().to_string(),
                        compte_rendu: compte_rendu.get_untracked().trim().to_string(),
                    };
                    ecriture.lancer(async move {
                        session::client().fdo_entretien(id, &e).await?;
                        Ok("Entretien consigné.".to_string())
                    });
                })>"Consigner l'entretien"</Bouton>
            </div>
        </details>
    }
}

#[component]
fn Retrait(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    view! {
        <details>
            <summary>"Retirer la fiche (départ de l'élève, erreur)"</summary>
            <ChampTexte id="fdo-retrait" libelle="Motif" valeur=motif/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let m = motif.get_untracked().trim().to_string();
                    if m.is_empty() { return }
                    ecriture.lancer(async move {
                        session::client().fdo_fiche_retirer(id, &m).await?;
                        Ok("Fiche retirée.".to_string())
                    });
                })>"Retirer"</Bouton>
            </div>
        </details>
    }
}
