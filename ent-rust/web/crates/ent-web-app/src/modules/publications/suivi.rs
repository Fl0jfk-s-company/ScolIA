//! Suivi de lecture (socle 17, AN3) : qui est touché, relance des seuls non-lecteurs, familles non touchées de
//! façon répétée. Le serveur juge le droit, la portée et l'état ; l'écran ne nomme jamais un parent (seuls les
//! élèves sont comptés et listés) et ne propose la relance qu'après un aperçu et une confirmation.

use ent_types::publications::{ApercuRelanceDto, PublicationDto};
use ent_web_ui::{Badge, Bouton, Squelette, Taille, TonEtat, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{
    corps_relance, libelle_famille_non_touchee, lignes_suivi, message_relance, texte_relance,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Bouton « Suivi de lecture » d'une publication : le contenu est chargé à la demande.
#[component]
pub fn SuiviPublication(p: PublicationDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let ouvert = RwSignal::new(false);
    view! {
        <div>
            <Bouton
                variante=Variante::Secondaire
                taille=Taille::Compacte
                libelle_accessible=format!("Suivi de lecture de {}", p.titre)
                on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))
            >
                {move || if ouvert.get() { "Masquer le suivi" } else { "Suivi de lecture" }}
            </Bouton>
            {move || ouvert.get().then(|| view! { <ContenuSuivi id=id ecriture=ecriture/> })}
        </div>
    }
}

#[component]
fn ContenuSuivi(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let suivi =
        LocalResource::new(move || async move { session::client().suivi_publication(id).await });
    let apercu = RwSignal::new(None::<ApercuRelanceDto>);
    // L'aperçu n'écrit rien : il ne doit pas faire relire la liste, qui refermerait le suivi.
    let lecture = Ecriture::nouveau(Callback::new(|_| {}));
    let relancer = Callback::new(move |_| {
        lecture.lancer(async move {
            let a = session::client().apercu_relance_publication(id).await?;
            apercu.set(Some(a));
            Ok("Aperçu de la relance prêt : vérifiez avant de confirmer.".to_string())
        });
    });
    let confirmer = Callback::new(move |_| {
        if let Some(a) = apercu.get_untracked() {
            ecriture.lancer(async move {
                let r = session::client()
                    .relancer_publication(id, &corps_relance(&a))
                    .await?;
                apercu.set(None);
                suivi.refetch();
                Ok(format!(
                    "Relance {} envoyée à {} personne(s). Il en reste {}.",
                    r.numero, r.nb_destinataires, r.relances_restantes
                ))
            });
        }
    });
    view! {
        {move || match suivi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement du suivi…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| suivi.refetch())/>
            }
            .into_any(),
            Some(Ok(s)) => {
                let lignes = lignes_suivi(&s);
                let refus = texte_relance(&s);
                let possible = s.relance_possible;
                let alternatif = s.canal_alternatif_propose;
                view! {
                    <section aria-label="Suivi de lecture">
                        {lignes.into_iter().map(|l| view! { <p>{l}</p> }).collect_view()}
                        {(!s.classes.is_empty()).then(|| view! {
                            <table class="ui-tableau">
                                <caption class="texte-attenue">"Par classe (élèves dont au moins un responsable a lu)"</caption>
                                <thead>
                                    <tr>
                                        <th scope="col">"Classe"</th>
                                        <th scope="col">"Élèves"</th>
                                        <th scope="col">"Touchés"</th>
                                        <th scope="col">"Pleinement"</th>
                                        <th scope="col">"Non touchés"</th>
                                    </tr>
                                </thead>
                                <tbody>
                                    {s.classes.iter().map(|c| view! {
                                        <tr>
                                            <th scope="row">{c.classe.clone()}</th>
                                            <td>{c.nb_eleves}</td>
                                            <td>{c.touches}</td>
                                            <td>{c.pleinement}</td>
                                            <td>{c.non_touches}</td>
                                        </tr>
                                    }).collect_view()}
                                </tbody>
                            </table>
                        })}
                        {(!s.non_touches_liste.is_empty()).then(|| view! {
                            <h3 class="vs-section-titre">"Élèves dont la famille n'a pas lu"</h3>
                            <ul>
                                {s.non_touches_liste.iter().map(|e| {
                                    let classe = e.classe.clone().map(|c| format!(" ({c})")).unwrap_or_default();
                                    view! {
                                        <li>
                                            {format!("{} {}{classe}", e.prenom, e.nom)}
                                            {(!e.joignable).then(|| view! {
                                                <Badge libelle="Aucun responsable joignable" ton=TonEtat::Avertissement/>
                                            })}
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        })}
                        {s.preuve_disponible.then(|| view! {
                            <p><a href=ent_web_api::lien_preuve_diffusion(id) download="">"Télécharger la preuve de diffusion"</a></p>
                        })}
                        {(!s.sans_prise.is_empty()).then(|| view! {
                            <h3 class="vs-section-titre">"Sans prise de connaissance"</h3>
                            <ul>
                                {s.sans_prise.iter().map(|x| view! { <li>{x.nom.clone()}</li> }).collect_view()}
                            </ul>
                        })}
                        {alternatif.then(|| view! {
                            <p role="status">
                                "Deux relances sont parties : proposez la version papier remise à l'élève, un courrier ou un appel de la vie scolaire."
                            </p>
                        })}
                        {refus.map(|m| view! { <p class="texte-attenue" role="status">{m}</p> })}
                        {possible.then(|| view! {
                            <RetourEcriture ecriture=lecture/>
                            <Bouton
                                variante=Variante::Secondaire
                                taille=Taille::Compacte
                                en_cours=lecture.en_cours
                                on_click=relancer
                            >
                                "Relancer les non-lecteurs"
                            </Bouton>
                        })}
                        {move || apercu.get().map(|a| view! {
                            <div role="group" aria-label="Confirmer la relance">
                                <p>{message_relance(&a)}</p>
                                <Bouton
                                    variante=Variante::Primaire
                                    taille=Taille::Compacte
                                    en_cours=ecriture.en_cours
                                    on_click=confirmer
                                >
                                    "Confirmer la relance"
                                </Bouton>
                                <Bouton
                                    variante=Variante::Secondaire
                                    taille=Taille::Compacte
                                    on_click=Callback::new(move |_| apercu.set(None))
                                >
                                    "Annuler"
                                </Bouton>
                            </div>
                        })}
                    </section>
                }
                .into_any()
            }
        }}
    }
}

/// Familles dont plusieurs informations dues n'ont pas été lues : signal interne pour le professeur principal, le
/// secrétariat ou la vie scolaire, dans leur périmètre. Absente sans bruit quand il n'y a rien (ou pas le droit).
#[component]
pub fn SectionFamillesNonTouchees() -> impl IntoView {
    let familles = LocalResource::new(|| async { session::client().familles_non_touchees().await });
    view! {
        {move || match familles.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="ra-section" aria-labelledby="pub-familles">
                    <h2 id="pub-familles" class="vs-section-titre">
                        {format!("Familles à joindre autrement ({})", l.len())}
                    </h2>
                    <p class="texte-attenue">
                        "Plusieurs informations dues n'ont été lues par aucun responsable. Ce signal reste dans l'établissement : version papier, courrier ou appel."
                    </p>
                    <ul class="jvs-liste">
                        {l.into_iter().map(|f| {
                            let classe = f.classe.clone().map(|c| format!(" ({c})")).unwrap_or_default();
                            view! {
                                <li class="jvs-ligne">
                                    <strong>{format!("{} {}{classe}", f.prenom, f.nom)}</strong>
                                    <span class="texte-attenue">
                                        {format!(" — {}", libelle_famille_non_touchee(f.nb_informations_non_lues))}
                                    </span>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
            }
            .into_any(),
            _ => ().into_any(),
        }}
    }
}
