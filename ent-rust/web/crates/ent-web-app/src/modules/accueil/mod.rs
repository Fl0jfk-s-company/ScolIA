//! Accueil « Aujourd'hui » (socle 29, lot P1) : la page est **composée par le serveur**
//! (`GET /portail/aujourdhui`, une requête) ; chaque profil reçoit ses tuiles, sous ses droits.
//! Le navigateur ne décide d'aucun droit et n'assemble rien : il affiche. Une source pas encore
//! codée n'a pas de tuile ; une source en erreur donne « indisponible, réessayer » sans faire
//! tomber la page (R-PO12). Aucune note n'est transportée (affichage sur geste, DP-03).

pub mod modele;

use ent_types::portail_langue::traduire;
use ent_web_api::types_portail::{
    ActionPortail, Bandeau, EtatTuile, LignePortail, ModePortail, PageAlerte, PortailAujourdhui,
    TuilePortail,
};
use ent_web_api::{ApiError, Creneau};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChargementLong, EnTetePage, EtatVide, GrilleBento, Largeur, LienBouton,
    Squelette, TonEtat, Tuile, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use chrono::Datelike;

use crate::composants_metier::seances::{
    libelle_moment, lien_appel, moment, prochaine, trier, Moment,
};
use crate::composants_metier::tableau_vs::modele::{
    reduire_tuile_vie_scolaire, CODE_TUILE_VIE_SCOLAIRE,
};
use crate::composants_metier::tableau_vs::TableauVieScolaire;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::portail::use_portail;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue, heure_courte, maintenant};

#[component]
pub fn PageAccueil() -> impl IntoView {
    let jour = aujourdhui();
    // Le détail ou le mode discret, demandé pour cette fois ; sans demande, le réglage de la personne s'applique.
    let discret = RwSignal::new(None::<bool>);
    // Une alerte déclenchée ou levée pendant que la page est ouverte la fait relire.
    let ctx = use_portail();
    let alerte = Memo::new(move |_| ctx.and_then(|p| p.alerte()));
    let portail = LocalResource::new(move || {
        alerte.track();
        let d = discret.get();
        async move { session::client().portail_aujourdhui(d).await }
    });
    let t = move |fr: &str| ctx.map_or_else(|| fr.to_string(), |p| p.traduire(fr));
    let langue = Memo::new(move |_| ctx.map_or_else(|| "fr".to_string(), |p| p.langue()));

    view! {
        <Title text="Aujourd'hui"/>
        {move || view! {
            <EnTetePage
                surtitre=date_longue(jour)
                titre=t("Bonjour")
                sous_titre=t("Voici votre journée.")
            />
        }}
        <div class="accueil-veine" aria-hidden="true"></div>
        <crate::modules::postbac::LienMonBts/>
        <crate::modules::postbac_crous_suivi::LienMaBourse/>
        {move || match portail.get() {
            None => view! {
                <GrilleBento libelle="Tableau de bord">
                    <Tuile id="chargement" largeur=Largeur::Douze>
                        <ChargementLong libelle="Chargement de votre journée…" rang=jour.ordinal() as usize/>
                    </Tuile>
                </GrilleBento>
            }
                .into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| portail.refetch())/>
            }
                .into_any(),
            Some(Ok(page)) => {
                let sens = if ent_types::portail_langue::droite_a_gauche(&page.langue) { "rtl" } else { "ltr" };
                let langue = page.langue.clone();
                view! {
                    <div lang=langue dir=sens>
                        <PortailRendu page=page jour=jour discret=discret on_reessayer=Callback::new(move |_| portail.refetch())/>
                    </div>
                }.into_any()
            }
        }}
        <PiedAccueil langue=langue/>
    }
}

#[component]
fn PortailRendu(
    page: PortailAujourdhui,
    jour: chrono::NaiveDate,
    discret: RwSignal<Option<bool>>,
    on_reessayer: Callback<()>,
) -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let langue = page.langue.clone();
    let est_discret = page.mode_discret;
    let (raccourcis, liens) = (page.raccourcis, page.liens);
    let vie_scolaire = Memo::new(move |_| moteur.get().peut_verifier_appels());
    let prof = modele::est_professeur(page.profil);
    // Mode alerte (lot P7) : la page entière est la page d'alerte, aucune autre tuile, rien de masquable.
    if let Some(alerte) = page.alerte {
        return view! { <PageAlerteVue alerte=alerte bandeaux=page.bandeaux on_fait=on_reessayer/> }.into_any();
    }
    let vide = page.tuiles.is_empty();
    let tuiles = StoredValue::new(page.tuiles);
    // L'en-tête dit déjà « Voici votre journée. » : on ne le répète que si le mode apporte une autre phrase.
    let phrase = modele::sous_titre(page.mode);
    let phrase_deja_dite = phrase == modele::sous_titre(ModePortail::Ordinaire);
    let phrase = traduire(&langue, phrase);
    let bouton_discret = traduire(&langue, modele::bouton_discret(est_discret));
    view! {
        {(!phrase_deja_dite).then(|| view! { <p class="texte-attenue">{phrase}</p> })}
        <Bandeaux visibles=page.bandeaux replies=page.bandeaux_replies/>
        <p class="accueil-discret">
            <Bouton variante=Variante::Discret taille=ent_web_ui::Taille::Compacte
                on_click=Callback::new(move |_| discret.set(Some(!est_discret)))>{bouton_discret}</Bouton>
        </p>
        <RaccourcisEtLiens raccourcis=raccourcis liens=liens langue=langue/>
        // Vie scolaire (CPE, AED, direction…) : tableau en panneaux ; le serveur revérifie chaque droit.
        {move || vie_scolaire.get().then(|| view! { <TableauVieScolaire/> })}
        <GrilleBento libelle="Tableau de bord">
            {move || (prof && droits.get().faire_appel).then(|| view! { <BlocProchainCours jour=jour/> })}
            {move || (droits.get().personnel && moteur.get().a("agenda.lieux.lire")).then(|| view! { <MesSallesDuJour jour=jour/> })}
            {move || {
                // Avec le tableau en panneaux, l'ancienne carte ne garde que ce que les panneaux n'ont pas.
                let reduire = vie_scolaire.get();
                tuiles
                    .get_value()
                    .into_iter()
                    .filter_map(|t| {
                        if reduire && t.code == CODE_TUILE_VIE_SCOLAIRE {
                            reduire_tuile_vie_scolaire(t)
                        } else {
                            Some(t)
                        }
                    })
                    .map(|t| view! { <TuileServeur tuile=t on_reessayer=on_reessayer/> })
                    .collect_view()
            }}
            {vide.then(|| view! {
                <Tuile id="rien" largeur=Largeur::Douze>
                    <EtatVide titre="Rien à afficher pour l'instant" message="Votre accueil se remplira au fil des modules ouverts à votre profil."/>
                </Tuile>
            })}
        </GrilleBento>
    }
    .into_any()
}

/// Raccourcis choisis par l'établissement et liens vers l'extérieur ; rien n'est affiché quand il n'y en a pas.
#[component]
fn RaccourcisEtLiens(
    raccourcis: Vec<ActionPortail>,
    liens: Vec<ActionPortail>,
    langue: String,
) -> impl IntoView {
    let (t_rac, t_liens) = (
        traduire(&langue, "Raccourcis"),
        traduire(&langue, "Liens utiles"),
    );
    view! {
        {(!raccourcis.is_empty()).then(|| view! {
            <nav class="accueil-liens" aria-label=t_rac>
                {raccourcis.into_iter().map(|a| view! { <LienBouton href=a.lien variante=Variante::Secondaire>{a.libelle}</LienBouton> }).collect_view()}
            </nav>
        })}
        {(!liens.is_empty()).then(|| view! {
            <nav class="accueil-liens accueil-liens--externes" aria-label=t_liens>
                {liens.into_iter().map(|a| view! {
                    <a href=a.lien target="_blank" rel="noopener noreferrer">{format!("{} (nouvel onglet)", a.libelle)}</a>
                }).collect_view()}
            </nav>
        })}
    }
}

/// Pied de l'accueil : mention d'accessibilité (R-PO32), aide et réglages.
#[component]
fn PiedAccueil(langue: Memo<String>) -> impl IntoView {
    view! {
        <footer class="accueil-pied">
            <a href="/accessibilite">{crate::modules::mentions::MENTION_ACCESSIBILITE}</a>
            <a href=navigation::MON_ACCUEIL>{move || traduire(&langue.get(), "Mon accueil")}</a>
            <a href=format!("{}?ecran=accueil", navigation::SIGNALER)>{move || traduire(&langue.get(), "Signaler un problème")}</a>
        </footer>
    }
}

/// Les tuiles d'un accueil inventé (« voir comme ») : on regarde, on ne clique pas.
#[component]
pub fn TuilesEnLecture(page: PortailAujourdhui) -> impl IntoView {
    view! {
        <div inert=true>
            <GrilleBento libelle="Aperçu de l'accueil">
                {page.tuiles.into_iter().map(|t| view! { <TuileServeur tuile=t on_reessayer=Callback::new(|_| ())/> }).collect_view()}
            </GrilleBento>
        </div>
    }
}

/// Un bandeau : la gravité en toutes lettres, un lien vers l'écran propriétaire, « Masquer » seulement si le
/// serveur le permet (jamais pour la sécurité).
#[component]
fn BandeauVue(bandeau: Bandeau, masquer: Callback<String>) -> impl IntoView {
    let titre = format!(
        "{} : {}",
        modele::prefixe_gravite(bandeau.gravite),
        bandeau.texte
    );
    let niveau = modele::niveau_bandeau(bandeau.gravite);
    let lien = bandeau.lien.clone();
    let corps = lien.map(|l| view! { <a href=l>"Voir le détail"</a> });
    if bandeau.masquable {
        let code = bandeau.code.clone();
        view! {
            <Alerte niveau=niveau titre=titre on_fermer=Callback::new(move |_| masquer.run(code.clone()))>
                {corps}
            </Alerte>
        }
        .into_any()
    } else {
        view! { <Alerte niveau=niveau titre=titre>{corps}</Alerte> }.into_any()
    }
}

/// Au plus deux bandeaux visibles ; les autres repliés. Masquer ne dure que le temps de la page.
#[component]
fn Bandeaux(visibles: Vec<Bandeau>, replies: Vec<Bandeau>) -> impl IntoView {
    let masques = RwSignal::new(Vec::<String>::new());
    let masquer = Callback::new(move |code: String| masques.update(|m| m.push(code)));
    let (v, r) = (StoredValue::new(visibles), StoredValue::new(replies));
    view! {
        <section class="accueil-bandeaux" aria-label="Informations importantes">
            {move || {
                let m = masques.get();
                modele::sans_masques(&v.get_value(), &m)
                    .into_iter()
                    .map(|b| view! { <BandeauVue bandeau=b masquer=masquer/> })
                    .collect_view()
            }}
            {move || {
                let m = masques.get();
                let liste = modele::sans_masques(&r.get_value(), &m);
                (!liste.is_empty()).then(|| view! {
                    <details class="accueil-bandeaux__replies">
                        <summary>{format!("Autres informations ({})", liste.len())}</summary>
                        {liste.into_iter().map(|b| view! { <BandeauVue bandeau=b masquer=masquer/> }).collect_view()}
                    </details>
                })
            }}
        </section>
    }
}

/// La page d'alerte (mode `alerte`, socle 14) : consigne officielle ; pour les personnels, les élèves dont on
/// est responsable maintenant. Le bouton « Je suis en sécurité avec … » n'apparaît que si le serveur l'offre.
#[component]
fn PageAlerteVue(
    alerte: PageAlerte,
    bandeaux: Vec<Bandeau>,
    on_fait: Callback<()>,
) -> impl IntoView {
    let PageAlerte {
        consigne,
        eleves_en_charge,
        action_securite,
    } = alerte;
    // Élèves que la personne peut pointer elle-même ; par défaut, tous sont avec elle, sauf ceux déjà signalés manquants :
    // les décocher dit qu'ils sont retrouvés.
    let cherches: Vec<uuid::Uuid> = eleves_en_charge
        .iter()
        .filter(|e| e.est_manquant())
        .filter_map(|e| e.eleve_id)
        .collect();
    let a_pointer: Vec<uuid::Uuid> = eleves_en_charge.iter().filter_map(|e| e.eleve_id).collect();
    let manquants = RwSignal::new(cherches.clone());
    let cherches = StoredValue::new(cherches);
    let ecriture = Ecriture::nouveau(on_fait);
    let pointage = action_securite.is_some() && !a_pointer.is_empty();
    let total = a_pointer.len();
    view! {
        <section class="accueil-alerte" aria-label="Alerte">
            {bandeaux
                .into_iter()
                .map(|b| view! { <BandeauVue bandeau=b masquer=Callback::new(|_| ())/> })
                .collect_view()}
            <h2>"Consigne officielle"</h2>
            <p class="accueil-alerte__consigne">{consigne}</p>
            {(!eleves_en_charge.is_empty()).then(|| view! {
                <h2>"Élèves dont vous êtes responsable maintenant"</h2>
                <ul class="ui-liste">
                    {eleves_en_charge.into_iter().map(|e| view! {
                        <li class="ui-liste__element">
                            <span class="ui-liste__principal">
                                <span class="ui-liste__titre">{e.libelle.clone()}</span>
                                <span class="ui-liste__detail">{e.presence}</span>
                            </span>
                            {e.eleve_id.filter(|_| pointage).map(|id| {
                                let nom = e.libelle.clone();
                                let coche = cherches.with_value(|c| c.contains(&id));
                                view! {
                                    <label class="ui-case" for=format!("alerte-{id}")>
                                        <input id=format!("alerte-{id}") type="checkbox" checked=coche
                                            aria-label=format!("{nom} n'est pas avec moi")
                                            on:change=move |ev| {
                                                let coche = event_target_checked(&ev);
                                                manquants.update(|m| {
                                                    m.retain(|x| *x != id);
                                                    if coche { m.push(id); }
                                                });
                                            }/>
                                        <span>"Pas avec moi"</span>
                                    </label>
                                }
                            })}
                        </li>
                    }).collect_view()}
                </ul>
            })}
            {pointage.then(|| view! {
                <RetourEcriture ecriture=ecriture/>
                <p>
                    <Bouton en_cours=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| {
                            let m = manquants.get_untracked();
                            let retrouves = cherches.with_value(|c| modele::retrouves(c, &m));
                            ecriture.lancer(async move {
                                let f = session::client().portail_en_securite(m, retrouves).await?;
                                Ok(modele::phrase_en_securite(f.en_securite, f.manquants))
                            });
                        })>
                        {move || modele::bouton_securite(total, manquants.with(Vec::len))}
                    </Bouton>
                </p>
            })}
            {action_securite.filter(|_| !pointage).map(|a| view! { <BoutonAction action=a/> })}
        </section>
    }
}

/// Séance en cours ou prochaine du professeur (existant conservé : « Faire l'appel »).
#[component]
fn BlocProchainCours(jour: chrono::NaiveDate) -> impl IntoView {
    let creneaux =
        LocalResource::new(
            move || async move { session::client().mes_creneaux(jour).await.map(trier) },
        );
    // Séances déjà appelées : `None` si on ne le sait pas, l'écran n'affirme alors rien.
    let faits =
        LocalResource::new(
            move || async move { session::client().mes_appels_faits(jour).await.ok() },
        );
    view! {
        <TuileProchainCours creneaux=creneaux jour=jour/>
        {move || match (creneaux.get(), faits.get()) {
            (Some(Ok(list)), Some(f)) if !list.is_empty() => Some(view! {
                <TuilesJournee creneaux=list faits=f jour=jour/>
            }),
            _ => None,
        }}
    }
}

/// « Appels du jour » (avancement) et « Séances du jour » (maquette Accueil), tirés des mêmes lectures.
#[component]
fn TuilesJournee(
    creneaux: Vec<Creneau>,
    faits: Option<Vec<uuid::Uuid>>,
    jour: chrono::NaiveDate,
) -> impl IntoView {
    let heure = maintenant();
    let etats: Option<Vec<_>> = faits.as_ref().map(|f| {
        creneaux
            .iter()
            .map(|c| modele::AvancementAppel::de(moment(c, heure), f.contains(&c.id)))
            .collect()
    });
    let avancement = etats.map(|etats| {
        let total = etats.len();
        let faits = etats
            .iter()
            .filter(|e| **e == modele::AvancementAppel::Fait)
            .count();
        view! {
            <Tuile id="appels-du-jour" titre="Appels du jour" largeur=Largeur::Quatre>
                <p class="accueil-appels__chiffre">
                    <span aria-hidden="true"><strong>{faits}</strong><span class="accueil-appels__total">{format!("/{total}")}</span></span>
                    <span class="ui-sr">{format!("{faits} appels faits sur {total} séances")}</span>
                </p>
                <div class="accueil-appels__jauge" aria-hidden="true">
                    {etats.iter().map(|e| view! { <span class=format!("accueil-appels__case accueil-appels__case--{}", e.classe())></span> }).collect_view()}
                </div>
                <ul class="accueil-appels__legende">
                    {modele::legende_appels(&etats).into_iter().map(|(c, t)| view! {
                        <li><span class=format!("accueil-appels__puce accueil-appels__case--{c}") aria-hidden="true"></span>{t}</li>
                    }).collect_view()}
                </ul>
            </Tuile>
        }
    });
    view! {
        {avancement}
        <Tuile id="seances-du-jour" titre="Séances du jour" largeur=Largeur::Douze>
            <ul class="ui-liste accueil-seances">
                {creneaux.into_iter().map(|c| {
                    let m = moment(&c, heure);
                    let fait = faits.as_ref().map(|f| f.contains(&c.id));
                    let (libelle, ton) = crate::modules::appel::etat_seance(Some(m), fait)
                        .unwrap_or(("À venir", TonEtat::Neutre));
                    view! {
                        <li>
                            <a class="ui-liste__lien" href=lien_appel(&c, jour)>
                                <span class="accueil-seances__heure">{heure_courte(&c.heure_debut).to_string()}</span>
                                <span class="ui-liste__principal">
                                    <span class="ui-liste__titre">{format!("{} · {}", c.classe, c.matiere_libelle)}</span>
                                </span>
                                <Badge libelle=libelle ton=ton/>
                            </a>
                        </li>
                    }
                }).collect_view()}
            </ul>
        </Tuile>
    }
}

/// Mes salles réservées aujourd'hui, celle en cours signalée ; rien à afficher = pas de tuile.
#[component]
fn MesSallesDuJour(jour: chrono::NaiveDate) -> impl IntoView {
    let miennes = LocalResource::new(move || async move {
        session::client().agenda_mes_reservations(jour, jour).await
    });
    view! {
        {move || {
            // Une lecture en échec ne fait pas tomber l'accueil : le planning des salles reste là.
            let lignes = match miennes.get() {
                Some(Ok(l)) => modele::salles_du_jour(&l, jour, maintenant()),
                _ => Vec::new(),
            };
            (!lignes.is_empty()).then(|| view! {
                <Tuile id="mes-salles" titre="Mes salles aujourd'hui" largeur=Largeur::Quatre>
                    <ul class="ui-liste">
                        {lignes.into_iter().map(|(titre, detail)| view! {
                            <li>
                                <a class="ui-liste__lien" href=navigation::SALLES>
                                    <span class="ui-liste__principal">
                                        <span class="ui-liste__titre">{titre}</span>
                                        <span class="ui-liste__detail">{detail}</span>
                                    </span>
                                </a>
                            </li>
                        }).collect_view()}
                    </ul>
                </Tuile>
            })
        }}
    }
}

/// Une tuile rendue par le serveur : une information, une action, un état vide signifiant.
#[component]
fn TuileServeur(tuile: TuilePortail, on_reessayer: Callback<()>) -> impl IntoView {
    let id = format!("tuile-{}", tuile.code.replace('.', "-"));
    let largeur = modele::largeur(tuile.largeur);
    let TuilePortail {
        titre,
        etat,
        principal,
        nombre,
        lignes,
        action,
        ..
    } = tuile;
    let corps = match etat {
        EtatTuile::Indisponible => view! {
            <p class="texte-attenue">"Indisponible pour le moment."</p>
            <p><Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| on_reessayer.run(()))>"Réessayer"</Bouton></p>
        }
            .into_any(),
        EtatTuile::Vide => view! { <p class="texte-attenue">{principal.unwrap_or_default()}</p> }.into_any(),
        EtatTuile::Ok => view! {
            {principal.map(|p| match nombre {
                Some(n) if n > 0 => view! {
                    <p class="accueil-chiffre">
                        <span class="accueil-chiffre__valeur">{n.to_string()}</span>
                        <span class="accueil-chiffre__libelle">{modele::sans_nombre(&p)}</span>
                    </p>
                }.into_any(),
                _ => view! { <p class="accueil-principal">{p}</p> }.into_any(),
            })}
            <ul class="ui-liste">
                {lignes.into_iter().map(|l| view! { <LigneServeur ligne=l/> }).collect_view()}
            </ul>
            {action.map(|a| view! { <BoutonAction action=a/> })}
        }
            .into_any(),
    };
    view! { <Tuile id=id titre=titre largeur=largeur>{corps}</Tuile> }
}

#[component]
fn BoutonAction(action: ActionPortail) -> impl IntoView {
    view! { <p class="accueil-cours__actions"><LienBouton href=action.lien variante=Variante::Secondaire>{action.libelle}</LienBouton></p> }
}

#[component]
fn LigneServeur(ligne: LignePortail) -> impl IntoView {
    let classe = modele::classe_ton(ligne.ton);
    let contenu = view! {
        <span class="ui-liste__principal">
            <span class="ui-liste__titre">{ligne.libelle}</span>
            {ligne.detail.map(|d| view! { <span class="ui-liste__detail">{d}</span> })}
        </span>
    };
    match ligne.lien {
        Some(href) => {
            view! { <li class=classe><a class="ui-liste__lien" href=href>{contenu}</a></li> }
                .into_any()
        }
        None => view! { <li class=classe>{contenu}</li> }.into_any(),
    }
}

#[component]
fn TuileProchainCours(
    creneaux: LocalResource<Result<Vec<Creneau>, ApiError>>,
    jour: chrono::NaiveDate,
) -> impl IntoView {
    let droits = use_droits();
    view! {
        <Tuile id="prochain-cours" largeur=Largeur::Huit accent=true>
            {move || match creneaux.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de votre journée…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| creneaux.refetch())/> }.into_any(),
                Some(Ok(list)) => match prochaine(&list, maintenant()) {
                    Some((c, m)) => {
                        let horaires = format!(
                            "{} – {}{}",
                            heure_courte(&c.heure_debut),
                            heure_courte(&c.heure_fin),
                            c.salle.as_ref().filter(|s| !s.is_empty()).map(|s| format!(" · Salle {s}")).unwrap_or_default(),
                        );
                        let lien = lien_appel(&c, jour);
                        view! {
                            <div class="accueil-cours">
                                <p class="accueil-cours__moment" class:accueil-cours__moment--maintenant=m == Moment::EnCours>
                                    {if m == Moment::EnCours { "Cours en cours".to_string() } else { format!("Prochain cours · {}", libelle_moment(m).to_lowercase()) }}
                                </p>
                                <h2 class="accueil-cours__titre">{format!("{}, ", c.matiere_libelle)}<em>{c.classe.clone()}</em></h2>
                                <p class="accueil-cours__detail">{horaires}</p>
                            </div>
                            <div class="accueil-cours__actions">
                                {move || droits.get().faire_appel.then(|| {
                                    let lien = lien.clone();
                                    view! { <LienBouton href=lien>"Faire l'appel"</LienBouton> }
                                })}
                                <LienBouton href=navigation::CAHIER variante=Variante::Secondaire>"Cahier de textes"</LienBouton>
                                <LienBouton href=navigation::EMPLOI_DU_TEMPS variante=Variante::Secondaire>"Emploi du temps"</LienBouton>
                            </div>
                        }
                            .into_any()
                    }
                    None => {
                        let (titre, message) = if list.is_empty() {
                            ("Pas de cours aujourd'hui", "Votre emploi du temps ne compte aucune séance ce jour.")
                        } else {
                            ("Journée terminée", "Toutes vos séances du jour sont passées.")
                        };
                        view! {
                            <EtatVide titre=titre message=message>
                                <LienBouton href=navigation::EMPLOI_DU_TEMPS variante=Variante::Secondaire>"Voir la semaine"</LienBouton>
                            </EtatVide>
                        }
                            .into_any()
                    }
                },
            }}
        </Tuile>
    }
}
