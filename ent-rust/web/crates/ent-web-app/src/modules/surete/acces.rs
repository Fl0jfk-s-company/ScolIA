//! Posture de vigilance, accès temporaires des prestataires et personnes refusées (socle 14, AS6), sur la page des
//! visiteurs. L'accueil lit les consignes et pointe les intervenants ; la direction saisit.

use ent_types::accueil::*;
use ent_web_ui::{Bouton, ChampTexte, Selection, Variante};
use leptos::prelude::*;

use super::modele::libelle;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

fn direction() -> Memo<bool> {
    let moteur = use_droits_moteur();
    Memo::new(move |_| moteur.get().a("accueil.securite.valider"))
}

#[component]
pub fn PostureAccueil() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let gere = direction();
    let niveau = RwSignal::new("vigilance".to_string());
    let consignes = RwSignal::new(String::new());
    let posture = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().posture().await }
    });
    Effect::new(move |_| {
        if let Some(Ok(p)) = posture.get() {
            niveau.set(p.niveau);
            consignes.set(p.consignes);
        }
    });
    let enregistrer = move |_| {
        let b = PostureDto {
            niveau: niveau.get_untracked(),
            consignes: consignes.get_untracked(),
            posee_le: None,
        };
        ecriture.lancer(async move {
            session::client().regler_posture(&b).await?;
            Ok("Posture enregistrée.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || posture.get().and_then(Result::ok).map(|p| view! {
            <section aria-label="Posture de vigilance">
                <p><strong>{format!("Posture : {}", libelle(&POSTURES, &p.niveau))}</strong></p>
                {(!p.consignes.is_empty()).then(|| view! { <p class="dis-texte">{p.consignes}</p> })}
            </section>
        })}
        <Show when=move || gere.get()>
            <details>
                <summary>"Changer la posture"</summary>
                <Selection id="pos-niveau" libelle="Niveau" valeur=niveau
                    options={POSTURES.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
                <label for="pos-consignes">"Consignes pour l'accueil"</label>
                <textarea id="pos-consignes" rows="3" maxlength="1000" prop:value=move || consignes.get()
                    on:input=move |ev| consignes.set(event_target_value(&ev))></textarea>
                <div class="dis-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
                </div>
            </details>
        </Show>
    }
}

/// `version` : compteur de la page, pour rafraîchir la liste des présents après un pointage.
#[component]
pub fn AccesAccueil(version: RwSignal<u32>) -> impl IntoView {
    let locale = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        locale.update(|v| *v += 1);
        version.update(|v| *v += 1);
    }));
    let gere = direction();
    let temporaires = LocalResource::new(move || {
        let _ = locale.get();
        async move { session::client().acces_prestataires().await }
    });
    let refuses = LocalResource::new(move || {
        let _ = locale.get();
        async move { session::client().acces_refuses().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section aria-labelledby="acc-temp">
            <h2 id="acc-temp" class="vs-section-titre">"Prestataires attendus"</h2>
            {move || temporaires.get().and_then(Result::ok).map(|l| if l.is_empty() {
                view! { <p>"Aucun accès temporaire en cours."</p> }.into_any()
            } else {
                view! { <ul class="dis-personnes">{l.into_iter().map(|a| view! { <Temporaire a=a gere=gere ecriture=ecriture/> }).collect_view()}</ul> }.into_any()
            })}
            <Show when=move || gere.get()>
                <NouveauTemporaire ecriture=ecriture/>
            </Show>
        </section>
        <section aria-labelledby="acc-refus">
            <h2 id="acc-refus" class="vs-section-titre">"Accès refusés"</h2>
            {move || refuses.get().and_then(Result::ok).map(|l| if l.is_empty() {
                view! { <p>"Aucun accès refusé en vigueur."</p> }.into_any()
            } else {
                view! { <ul class="dis-personnes">{l.into_iter().map(|r| view! { <Refus r=r gere=gere ecriture=ecriture/> }).collect_view()}</ul> }.into_any()
            })}
            <Show when=move || gere.get()>
                <NouveauRefus ecriture=ecriture/>
            </Show>
        </section>
    }
}

#[component]
fn Temporaire(a: AccesTemporaireDto, gere: Memo<bool>, ecriture: Ecriture) -> impl IntoView {
    let id = a.id;
    let organisme = a.organisme.clone();
    let referent = a.referent.clone();
    let lignes: Vec<String> = a.intervenants.lines().map(str::to_string).collect();
    let clore = move |_| {
        ecriture.lancer(async move {
            session::client().clore_acces_prestataire(id).await?;
            Ok("Accès clos.".to_string())
        })
    };
    view! {
        <li class="dis-personne">
            <p><strong>{a.organisme.clone()}</strong>{format!(" · référent {} · du {} au {}", a.referent, a.debut.format("%d/%m"), a.fin.format("%d/%m"))}</p>
            <ul>
                {lignes.into_iter().map(|nom| {
                    let (org, refe, n) = (organisme.clone(), referent.clone(), nom.clone());
                    let pointer = move |_| {
                        let (prenom, famille) = n.split_once(' ').unwrap_or(("-", n.as_str()));
                        let b = VisiteSaisieDto {
                            nom: famille.to_string(),
                            prenom: prenom.to_string(),
                            organisme: Some(org.clone()),
                            motif: "prestataire".to_string(),
                            service_visite: Some(refe.clone()),
                            ..Default::default()
                        };
                        ecriture.lancer(async move {
                            let v = session::client().enregistrer_visite(&b).await?;
                            Ok(match v.acces_refuse {
                                Some(c) => format!("Arrivée enregistrée. ATTENTION, accès refusé à ce nom, voir la direction : {c}"),
                                None => "Arrivée enregistrée.".to_string(),
                            })
                        });
                    };
                    view! {
                        <li>{nom.clone()}" "
                            <Show when=move || a.en_cours>
                                <Bouton variante=Variante::Discret on_click=Callback::new(pointer.clone())>"Arrivé"</Bouton>
                            </Show>
                        </li>
                    }
                }).collect_view()}
            </ul>
            <Show when=move || gere.get()>
                <Bouton variante=Variante::Discret on_click=Callback::new(clore)>"Clore l'accès"</Bouton>
            </Show>
        </li>
    }
}

#[component]
fn NouveauTemporaire(ecriture: Ecriture) -> impl IntoView {
    let organisme = RwSignal::new(String::new());
    let referent = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let intervenants = RwSignal::new(String::new());
    let creer = move |_| {
        let (Ok(d), Ok(f)) = (debut.get_untracked().parse(), fin.get_untracked().parse()) else {
            ecriture
                .erreur
                .set(Some("Indiquez les deux dates.".to_string()));
            return;
        };
        let b = AccesTemporaireSaisieDto {
            organisme: organisme.get_untracked(),
            referent: referent.get_untracked(),
            debut: d,
            fin: f,
            intervenants: intervenants.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().creer_acces_prestataire(&b).await?;
            for s in [organisme, referent, intervenants] {
                s.try_set(String::new());
            }
            Ok("Accès temporaire créé.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Ajouter un accès temporaire"</summary>
            <ChampTexte id="tmp-org" libelle="Entreprise ou organisme" valeur=organisme/>
            <ChampTexte id="tmp-ref" libelle="Référent dans l'établissement" valeur=referent/>
            <ChampTexte id="tmp-du" libelle="Du" valeur=debut genre="date"/>
            <ChampTexte id="tmp-au" libelle="au" valeur=fin genre="date"/>
            <label for="tmp-noms">"Intervenants, un par ligne (prénom puis nom)"</label>
            <textarea id="tmp-noms" rows="4" maxlength="2000" prop:value=move || intervenants.get()
                on:input=move |ev| intervenants.set(event_target_value(&ev))></textarea>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(creer)>"Créer"</Bouton>
            </div>
        </details>
    }
}

#[component]
fn Refus(r: AccesRefuseDto, gere: Memo<bool>, ecriture: Ecriture) -> impl IntoView {
    let id = r.id;
    let motif_levee = RwSignal::new(String::new());
    let lever = move |_| {
        let m = motif_levee.get_untracked();
        ecriture.lancer(async move {
            session::client().lever_acces_refuse(id, &m).await?;
            Ok("Accès refusé levé.".to_string())
        });
    };
    view! {
        <li class="dis-personne">
            <p><strong>{format!("{} {}", r.prenom, r.nom)}</strong>{r.fin.map(|f| format!(" · jusqu'au {}", f.format("%d/%m/%Y")))}</p>
            <p class="dis-texte">{r.consigne}</p>
            {r.motif.map(|m| view! { <p class="texte-attenue">{format!("Motif (direction) : {m}")}</p> })}
            <Show when=move || gere.get()>
                <details>
                    <summary>"Lever"</summary>
                    <ChampTexte id=format!("lev-{id}") libelle="Motif de la levée" valeur=motif_levee/>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(lever)>"Lever l'interdiction"</Bouton>
                </details>
            </Show>
        </li>
    }
}

#[component]
fn NouveauRefus(ecriture: Ecriture) -> impl IntoView {
    let nom = RwSignal::new(String::new());
    let prenom = RwSignal::new(String::new());
    let consigne = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let creer = move |_| {
        let b = AccesRefuseSaisieDto {
            nom: nom.get_untracked(),
            prenom: prenom.get_untracked(),
            consigne: consigne.get_untracked(),
            motif: motif.get_untracked(),
            fin: fin.get_untracked().parse().ok(),
        };
        ecriture.lancer(async move {
            session::client().refuser_acces(&b).await?;
            for s in [nom, prenom, consigne, motif, fin] {
                s.try_set(String::new());
            }
            Ok("Accès refusé enregistré.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Refuser l'accès à une personne"</summary>
            <ChampTexte id="ref-nom" libelle="Nom" valeur=nom/>
            <ChampTexte id="ref-prenom" libelle="Prénom" valeur=prenom/>
            <ChampTexte id="ref-consigne" libelle="Consigne montrée à l'accueil" valeur=consigne/>
            <ChampTexte id="ref-motif" libelle="Motif, vu de la seule direction" valeur=motif/>
            <ChampTexte id="ref-fin" libelle="Jusqu'au (facultatif)" valeur=fin genre="date"/>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(creer)>"Enregistrer"</Bouton>
            </div>
        </details>
    }
}
