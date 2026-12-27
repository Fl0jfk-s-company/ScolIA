//! Self et badges (socle 40, lot R2).
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Passage en une seconde, écarts du jour | `/web/repas/self` | `repas.scanner` ou `repas.gerer` |
//! | Badges, lecteurs, réglage, attestation des consignes | `/web/repas/badges` | `repas.gerer` |
//!
//! La carte ne montre ni dette, ni motif d'absence, ni maladie (R-RS14) : le serveur ne les envoie pas. Le code
//! d'un badge n'est montré qu'à l'émission, avec son code-barres à imprimer (Code 39, lu par un lecteur USB).

use ent_web_api::repas_exploitation::{BadgeEmisDto, CarteSelfDto, ReglageRepasDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{lecture_consignes, libelle_cause, options_kinds};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris};

/// Motifs Code 39 (barre, espace, … : `w` large, `n` étroit).
const CODE39: [(char, &str); 37] = [
    ('0', "nnnwwnwnn"),
    ('1', "wnnwnnnnw"),
    ('2', "nnwwnnnnw"),
    ('3', "wnwwnnnnn"),
    ('4', "nnnwwnnnw"),
    ('5', "wnnwwnnnn"),
    ('6', "nnwwwnnnn"),
    ('7', "nnnwnnwnw"),
    ('8', "wnnwnnwnn"),
    ('9', "nnwwnnwnn"),
    ('A', "wnnnnwnnw"),
    ('B', "nnwnnwnnw"),
    ('C', "wnwnnwnnn"),
    ('D', "nnnnwwnnw"),
    ('E', "wnnnwwnnn"),
    ('F', "nnwnwwnnn"),
    ('G', "nnnnnwwnw"),
    ('H', "wnnnnwwnn"),
    ('I', "nnwnnwwnn"),
    ('J', "nnnnwwwnn"),
    ('K', "wnnnnnnww"),
    ('L', "nnwnnnnww"),
    ('M', "wnwnnnnwn"),
    ('N', "nnnnwnnww"),
    ('O', "wnnnwnnwn"),
    ('P', "nnwnwnnwn"),
    ('Q', "nnnnnnwww"),
    ('R', "wnnnnnwwn"),
    ('S', "nnwnnnwwn"),
    ('T', "nnnnwnwwn"),
    ('V', "nwwnnnnnw"),
    ('W', "wwwnnnnnn"),
    ('X', "nwnnwnnnw"),
    ('Y', "wwnnwnnnn"),
    ('Z', "nwwnwnnnn"),
    ('*', "nwnnwnwnn"),
    ('U', "wwnnnnnnw"),
];

/// Barres `(position, largeur)` d'un code, encadré des `*` de début et de fin ; largeur totale en second.
/// `None` si un caractère n'est pas dans la table.
pub fn barres_code39(code: &str) -> Option<(Vec<(u32, u32)>, u32)> {
    let mut x = 0u32;
    let mut barres = Vec::new();
    for c in std::iter::once('*')
        .chain(code.chars())
        .chain(std::iter::once('*'))
    {
        let motif = CODE39.iter().find(|(k, _)| *k == c)?.1;
        for (i, e) in motif.chars().enumerate() {
            let l = if e == 'w' { 3 } else { 1 };
            if i % 2 == 0 {
                barres.push((x, l));
            }
            x += l;
        }
        // Espace étroit entre deux caractères.
        x += 1;
    }
    Some((barres, x.saturating_sub(1)))
}

#[component]
fn CarteBadge(badge: BadgeEmisDto, nom: String) -> impl IntoView {
    let dessin = barres_code39(&badge.code).map(|(barres, largeur)| {
        view! {
            <svg viewBox=format!("-10 0 {} 40", largeur + 20) width="320" height="80" role="img"
                aria-label="Code-barres du badge" preserveAspectRatio="none">
                {barres.into_iter().map(|(x, l)| view! {
                    <rect x=x.to_string() y="0" width=l.to_string() height="40" fill="#000"/>
                }).collect_view()}
            </svg>
        }
    });
    view! {
        <div class="ui-carte">
            <p><strong>{nom}</strong></p>
            {dessin}
            <p><code>{badge.code.clone()}</code></p>
            <p class="texte-attenue">"Ce code n'est montré qu'une fois : imprimez la carte maintenant."</p>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| imprimer())>"Imprimer"</Bouton>
        </div>
    }
}

#[cfg(feature = "hydrate")]
pub(crate) fn imprimer() {
    if let Some(w) = web_sys::window() {
        let _ = w.print();
    }
}

#[cfg(not(feature = "hydrate"))]
pub(crate) fn imprimer() {}

// ───────────────────────────────────── Self ─────────────────────────────────────

/// Page « Self » : `/web/repas/self`.
#[component]
pub fn PageSelf() -> impl IntoView {
    let moteur = use_droits_moteur();
    let badge = RwSignal::new(String::new());
    let kind = RwSignal::new("midi".to_string());
    let carte = RwSignal::new(None::<CarteSelfDto>);
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));

    let envoyer = Callback::new(move |eleve: Option<Uuid>| {
        let code = badge.get_untracked().trim().to_string();
        if eleve.is_none() && code.is_empty() {
            return;
        }
        // La carte précédente disparaît avant la réponse : jamais la fiche d'un autre à côté d'une erreur.
        carte.set(None);
        let k = kind.get_untracked();
        ecriture.lancer(async move {
            let c = session::client()
                .repas_self_passage(eleve.is_none().then_some(code.as_str()), eleve, &k)
                .await?;
            let message = if c.enregistre {
                "Passage enregistré."
            } else {
                "Passage non enregistré."
            };
            badge.set(String::new());
            carte.set(Some(c));
            Ok(message.to_string())
        });
    });

    view! {
        <Title text="Self"/>
        <EnTetePage
            surtitre="Cantine".to_string()
            titre="Self".to_string()
            sous_titre="Présentez le badge : vert, on sert ; orange, on lit pourquoi.".to_string()
        />
        {move || {
            let m = moteur.get();
            if !(m.peut_scanner_repas() || m.peut_gerer_repas()) {
                return view! {
                    <EtatVide titre="Écran réservé" message="Le self est réservé au personnel de la restauration."/>
                }.into_any();
            }
            let gerer = m.peut_gerer_repas();
            view! {
                <section class="classe-section">
                    <Selection id="self-service" libelle="Service" valeur=kind options=options_kinds()/>
                    <form on:submit=move |ev: leptos::ev::SubmitEvent| { ev.prevent_default(); envoyer.run(None); } novalidate=true>
                        <ChampTexte id="self-badge" libelle="Badge" valeur=badge/>
                        <Bouton soumettre=true variante=Variante::Primaire
                            en_cours=Signal::derive(move || ecriture.en_cours.get())>"Passer"</Bouton>
                    </form>
                    <RechercheEleve id="self-eleve" libelle="Sans badge : nom de l'élève"
                        on_choisir=Callback::new(move |(id, _): (Uuid, String)| envoyer.run(Some(id)))/>
                    <RetourEcriture ecriture=ecriture/>
                    {move || carte.get().map(vue_carte)}
                </section>
                {gerer.then(|| view! { <Ecarts version=version/> })}
            }.into_any()
        }}
    }
}

fn vue_carte(c: CarteSelfDto) -> impl IntoView {
    let consignes = lecture_consignes(&c.consignes);
    let (libelle, ton) = if c.verte {
        ("Vert", TonEtat::Ok)
    } else {
        ("Orange", TonEtat::Avertissement)
    };
    view! {
        <div class="ui-carte" role="status">
            <p><Badge libelle=libelle ton=ton/></p>
            <p><strong>{format!("{} {}", c.prenom, c.nom.to_uppercase())}</strong>
                " " {c.classe.clone().unwrap_or_default()}</p>
            {c.raisons.iter().map(|r| view! { <p>{r.clone()}</p> }).collect_view()}
            {c.premier_passage.map(|d| view! { <p>{format!("Premier passage : {}", date_heure_paris(d))}</p> })}
            <p>{if c.enregistre { "Passage enregistré." } else { "Passage non enregistré." }}</p>
            {consignes.map(|(niveau, message, liste)| view! {
                <Alerte niveau=niveau titre=message/>
                <ul>{liste.into_iter().map(|(_, l)| view! { <li>{l}</li> }).collect_view()}</ul>
            })}
        </div>
    }
}

#[component]
fn Ecarts(version: RwSignal<u32>) -> impl IntoView {
    let ecarts = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().repas_self_ecarts(aujourdhui()).await }
    });
    view! {
        <section class="classe-section" aria-labelledby="self-ecarts">
            <h2 id="self-ecarts">"Saisies après coup, annulations et re-passages du jour"</h2>
            {move || match ecarts.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ecarts.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun écart aujourd'hui."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|e| {
                            let nature = match e.nature.as_str() {
                                "saisi_apres_coup" => "Saisi après coup",
                                "annule" => "Annulé",
                                _ => "Re-passage",
                            };
                            let cause = e.cause.as_deref().map(|c| format!(" ({})", libelle_cause(c))).unwrap_or_default();
                            view! {
                                <li class="ui-liste__element"><div class="ui-liste__principal">
                                    <span class="ui-liste__titre">{format!("{} {}", e.prenom, e.nom.to_uppercase())}</span>
                                    <span class="ui-liste__detail">
                                        {format!("{nature}{cause} — {}", date_heure_paris(e.a))}
                                    </span>
                                </div></li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

// ───────────────────────────────────── Badges et réglages ─────────────────────────────────────

/// Page « Badges du self » : `/web/repas/badges`.
#[component]
pub fn PageBadges() -> impl IntoView {
    let moteur = use_droits_moteur();
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <Title text="Badges du self"/>
        <EnTetePage
            surtitre="Cantine".to_string()
            titre="Badges du self".to_string()
            sous_titre="Cartes des élèves, lecteurs, consignes de la semaine et règle du self.".to_string()
        />
        {move || {
            if !moteur.get().peut_gerer_repas() {
                return view! {
                    <EtatVide titre="Écran réservé" message="Les badges sont gérés par le responsable de la restauration."/>
                }.into_any();
            }
            view! {
                <section class="classe-section">
                    <h2>"Badge d'un élève"</h2>
                    <RechercheEleve id="badges-eleve" libelle="Nom de l'élève"
                        on_choisir=Callback::new(move |e| choisi.set(Some(e)))/>
                    {move || choisi.get().map(|(id, nom)| view! { <BadgesEleve eleve=id nom=nom/> })}
                </section>
                <Attestation/>
                <Appareils/>
                <Reglage/>
            }.into_any()
        }}
    }
}

#[component]
fn BadgesEleve(eleve: Uuid, nom: String) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let emis = RwSignal::new(None::<BadgeEmisDto>);
    let cause = RwSignal::new("perdu".to_string());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let badges = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().repas_badges(eleve).await }
    });
    let nom_carte = nom.clone();
    view! {
        <p><strong>{nom}</strong></p>
        <RetourEcriture ecriture=ecriture/>
        {move || emis.get().map(|b| view! { <CarteBadge badge=b nom=nom_carte.clone()/> })}
        {move || match badges.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des badges…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| badges.refetch())/>
            }.into_any(),
            Some(Ok(l)) => {
                let actif = l.iter().any(|b| b.actif_au.is_none());
                view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|b| view! {
                            <li class="ui-liste__element"><div class="ui-liste__principal">
                                <span class="ui-liste__titre">{format!("Carte …{}", b.fin_affichee)}</span>
                                <span class="ui-liste__detail">
                                    {match b.actif_au {
                                        None => format!("active depuis le {}", date_heure_paris(b.actif_du)),
                                        Some(f) => format!("close le {} ({})", date_heure_paris(f),
                                            b.cause_fin.unwrap_or_default()),
                                    }}
                                </span>
                            </div></li>
                        }).collect_view()}
                    </ul>
                    {if actif {
                        view! {
                            <Selection id="badge-cause" libelle="Pourquoi" valeur=cause options=vec![
                                ("perdu".to_string(), "Perdue".to_string()),
                                ("remplace".to_string(), "Abîmée ou remplacée".to_string()),
                                ("depart".to_string(), "Départ de l'élève".to_string()),
                                ("autre".to_string(), "Autre".to_string()),
                            ]/>
                            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                                on_click=Callback::new(move |_| {
                                    let c = cause.get_untracked();
                                    ecriture.lancer(async move {
                                        let b = session::client().repas_badge_remplacer(eleve, &c).await?;
                                        emis.set(Some(b));
                                        Ok("Nouvelle carte émise.".to_string())
                                    })
                                })>"Remplacer la carte"</Bouton>
                            <Bouton variante=Variante::Danger en_cours=Signal::derive(move || ecriture.en_cours.get())
                                on_click=Callback::new(move |_| {
                                    let c = cause.get_untracked();
                                    ecriture.lancer(async move {
                                        session::client().repas_badge_desactiver(eleve, &c).await?;
                                        emis.set(None);
                                        Ok("Carte désactivée.".to_string())
                                    })
                                })>"Désactiver sans remplacer"</Bouton>
                        }.into_any()
                    } else {
                        view! {
                            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                                on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        let b = session::client().repas_badge_emettre(eleve).await?;
                                        emis.set(Some(b));
                                        Ok("Carte émise.".to_string())
                                    })
                                })>"Émettre une carte"</Bouton>
                        }.into_any()
                    }}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Attestation() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let att = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().repas_attestation().await }
    });
    let attester = move |mode: &'static str| {
        ecriture.lancer(async move {
            session::client().repas_attester(mode).await?;
            Ok("Attestation enregistrée.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="repas-attestation">
            <h2 id="repas-attestation">"Consignes alimentaires de la semaine"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match att.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| att.refetch())/>
                }.into_any(),
                Some(Ok(a)) => match a.mode.as_deref() {
                    Some(m) => view! {
                        <p>{if m == "n1_actif" {
                            "Attesté : consignes publiées dans ScolIA."
                        } else {
                            "Attesté : liste signée de l'infirmière affichée en cuisine."
                        }}</p>
                    }.into_any(),
                    None => view! {
                        <Alerte niveau=Niveau::Avertissement titre="Liste des consignes non attestée cette semaine."/>
                        {a.sante_active.then(|| view! {
                            <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| attester("n1_actif"))>
                                "Les consignes sont publiées dans ScolIA"
                            </Bouton>
                        })}
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| attester("liste_papier"))>
                            "La liste papier signée est affichée en cuisine"
                        </Bouton>
                    }.into_any(),
                },
            }}
        </section>
    }
}

#[component]
fn Appareils() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let libelle = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().repas_appareils().await }
    });
    view! {
        <section class="classe-section" aria-labelledby="repas-appareils">
            <h2 id="repas-appareils">"Lecteurs et tablettes du self"</h2>
            <ChampTexte id="appareil-libelle" libelle="Nom du lecteur ou de la tablette" valeur=libelle/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let l = libelle.get_untracked();
                ecriture.lancer(async move {
                    session::client().repas_appareil_enregistrer(&l).await?;
                    libelle.set(String::new());
                    Ok("Appareil enregistré.".to_string())
                })
            })>"Enregistrer"</Bouton>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|a| {
                            let (id, actif) = (a.id, a.actif);
                            view! {
                                <li class="ui-liste__element"><div class="ui-liste__principal">
                                    <span class="ui-liste__titre">{a.libelle}</span>
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().repas_appareil_actif(id, !actif).await?;
                                            Ok("Appareil mis à jour.".to_string())
                                        })
                                    })>{if actif { "Désactiver" } else { "Réactiver" }}</Bouton>
                                </div></li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Reglage() -> impl IntoView {
    let reglage = LocalResource::new(|| async { session::client().repas_reglage().await });
    view! {
        <section class="classe-section" aria-labelledby="repas-reglage">
            <h2 id="repas-reglage">"Règles du self et de la cuisine"</h2>
            {move || match reglage.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglage.refetch())/>
                }.into_any(),
                Some(Ok(r)) => view! { <FormReglage initial=r/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormReglage(initial: ReglageRepasDto) -> impl IntoView {
    let servir = RwSignal::new(initial.servir_hors_droit);
    let part = RwSignal::new(initial.part_option_pct.to_string());
    let semaines = RwSignal::new(initial.semaines_coefficient.to_string());
    let temoin = RwSignal::new(initial.temoin_jours.to_string());
    // Températures saisies en degrés entiers, gardées en dixièmes.
    let froid = RwSignal::new((initial.froid_max_dixiemes / 10).to_string());
    let chaud = RwSignal::new((initial.chaud_min_dixiemes / 10).to_string());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| ()));
    let enregistrer = Callback::new(move |_: ()| {
        let lu = (
            part.get_untracked().trim().parse::<i16>(),
            semaines.get_untracked().trim().parse::<i16>(),
            temoin.get_untracked().trim().parse::<i16>(),
            froid.get_untracked().trim().parse::<i32>(),
            chaud.get_untracked().trim().parse::<i32>(),
        );
        let (Ok(p), Ok(s), Ok(t), Ok(f), Ok(c)) = lu else {
            erreur.set(Some("Saisissez des nombres entiers.".to_string()));
            return;
        };
        erreur.set(None);
        let r = ReglageRepasDto {
            servir_hors_droit: servir.get_untracked(),
            part_option_pct: p,
            semaines_coefficient: s,
            temoin_jours: t,
            froid_max_dixiemes: f.saturating_mul(10),
            chaud_min_dixiemes: c.saturating_mul(10),
        };
        ecriture.lancer(async move {
            session::client().repas_reglage_poser(r).await?;
            Ok("Règles enregistrées.".to_string())
        });
    });
    view! {
        <Case id="reglage-servir" libelle="Servir un élève sans repas prévu (carte orange)" coche=servir/>
        <ChampTexte id="reglage-part" libelle="Part de l'option végétarienne ou B dans la prévision (%)" valeur=part/>
        <ChampTexte id="reglage-semaines" libelle="Semaines observées pour le taux de présence" valeur=semaines/>
        <ChampTexte id="reglage-temoin" libelle="Conservation des plats témoins (jours)" valeur=temoin/>
        <ChampTexte id="reglage-froid" libelle="Température maximale du froid (°C)" valeur=froid/>
        <ChampTexte id="reglage-chaud" libelle="Température minimale du chaud (°C)" valeur=chaud/>
        {move || erreur.get().map(|e| view! { <Alerte niveau=Niveau::Erreur titre=e/> })}
        <RetourEcriture ecriture=ecriture/>
        <Bouton variante=Variante::Primaire on_click=enregistrer>"Enregistrer les règles"</Bouton>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code39_a_trois_elements_larges_par_caractere_et_couvre_l_alphabet_des_badges() {
        for (c, m) in CODE39 {
            assert_eq!(m.len(), 9, "{c}");
            assert_eq!(m.chars().filter(|x| *x == 'w').count(), 3, "{c}");
        }
        let mut motifs: Vec<&str> = CODE39.iter().map(|(_, m)| *m).collect();
        motifs.sort_unstable();
        motifs.dedup();
        assert_eq!(motifs.len(), CODE39.len());
        assert!(barres_code39("0123456789ABCDEFGHJKMNPQRSTVWXYZ").is_some());
        // Deux `*` et un caractère : 3 × 5 barres.
        assert_eq!(barres_code39("A").map(|(b, _)| b.len()), Some(15));
        assert!(barres_code39("é").is_none());
    }
}
