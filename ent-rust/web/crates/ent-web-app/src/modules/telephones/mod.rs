//! **Téléphones** (socle 11, lot MB7). « Mes téléphones » (dans la page Sécurité) : déclarer une perte, voir ce que
//! l'appareil emportait. `/web/securite/telephones` (`mobile.parc.gerer`) : parc de l'établissement, effacement à
//! distance et durées hors ligne. L'écran ne calcule aucun droit : le serveur décide.

use ent_web_api::{
    AppareilParcDto, InventairePerteDto, ProfilHorsLigneDto, ProfilReglageSaisieDto,
};
use ent_web_ui::{
    Alerte, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Niveau, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn quand(d: chrono::DateTime<chrono::Utc>) -> String {
    d.with_timezone(&chrono::Local)
        .format("%d/%m/%Y à %H:%M")
        .to_string()
}

/// Ce que dit l'inventaire d'un appareil perdu.
pub fn phrase_inventaire(i: &InventairePerteDto) -> String {
    if i.baux.is_empty() {
        return "L'appareil est bloqué. Aucune donnée hors ligne n'y était autorisée.".to_string();
    }
    let quoi = i
        .baux
        .iter()
        .map(|b| b.libelle.to_lowercase())
        .collect::<Vec<_>>()
        .join(", ");
    let fin = i
        .baux
        .iter()
        .map(|b| b.expire_le)
        .max()
        .map(quand)
        .unwrap_or_default();
    format!(
        "L'appareil est bloqué. Il pouvait encore garder : {quoi} ({} personne(s) concernée(s), sensibilité {}). Ces données \
         s'effacent au prochain contact, et au plus tard le {fin}.",
        i.nb_personnes, i.sensibilite_max
    )
}

/// Section « Mes téléphones » de la page Sécurité (tout compte).
#[component]
pub fn SectionMesTelephones() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let inventaire = RwSignal::new(None::<String>);
    let ouvert = RwSignal::new(false);
    let choisi = RwSignal::new(None::<Uuid>);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().mes_telephones().await }
    });
    let confirmer = Callback::new(move |_| {
        ouvert.set(false);
        let Some(id) = choisi.get_untracked() else {
            ecriture.manque("Choisissez une personne.");
            return;
        };
        ecriture.lancer(async move {
            let i = session::client().telephone_perdu(id).await?;
            inventaire.set(Some(phrase_inventaire(&i)));
            Ok("Téléphone bloqué.".to_string())
        });
    });
    view! {
        <section class="securite__bloc" aria-labelledby="securite-telephones-titre">
            <h2 id="securite-telephones-titre" class="securite__titre">"Mes téléphones"</h2>
            <p>"Perdu ou volé ? Bloquez-le : il est déconnecté et ses données hors ligne s'effacent."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || inventaire.get().map(|m| view! { <Alerte niveau=Niveau::Info titre=m/> })}
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de vos téléphones…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(v)) => {
                    let actifs: Vec<_> = v.into_iter().filter(|a| a.revoque_le.is_none()).collect();
                    if actifs.is_empty() {
                        view! { <p class="texte-attenue">"Aucun téléphone associé à votre compte."</p> }.into_any()
                    } else {
                        view! {
                            <ul class="ui-liste">
                                {actifs.into_iter().map(|a| {
                                    let id = a.id;
                                    view! {
                                        <li class="ui-liste__element">
                                            <div class="ui-liste__principal">
                                                <span class="ui-liste__titre">{a.nom}</span>
                                                <span class="ui-liste__detail">{format!("Dernière utilisation le {}", quand(a.derniere_vue_le))}</span>
                                                <div>
                                                    <Bouton variante=Variante::Danger
                                                        desactive=Signal::derive(move || ecriture.en_cours.get())
                                                        on_click=Callback::new(move |_| { choisi.set(Some(id)); ouvert.set(true); })>
                                                        "Perdu ou volé"
                                                    </Bouton>
                                                </div>
                                            </div>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }
                }
            }}
            <Confirmation ouvert=ouvert id="telephone-perdu" titre="Bloquer ce téléphone ?"
                message="Il sera déconnecté et ne pourra plus servir à ce compte. Vous pourrez associer un autre téléphone."
                libelle_confirmer="Bloquer" danger=true on_confirmer=confirmer/>
        </section>
    }
}

// ═══════════════════════════════════ Parc de l'établissement ═══════════════════════════════════

#[component]
pub fn PageParcTelephones() -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <Title text="Téléphones"/>
        <EnTetePage titre="Téléphones".to_string()
            sous_titre="Téléphones liés aux comptes de l'établissement, effacement à distance et durées hors ligne.".to_string()/>
        {move || if moteur.get().peut_gerer_parc_mobile() {
            view! { <SectionParc/> <SectionDurees/> }.into_any()
        } else {
            view! { <EtatVide titre="Écran réservé" message="Le parc des téléphones est réservé à la direction et à l'administration."/> }.into_any()
        }}
    }
}

#[component]
fn SectionParc() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let inventaire = RwSignal::new(None::<String>);
    let ouvert = RwSignal::new(false);
    let ouvert_effacer = RwSignal::new(false);
    let choisi = RwSignal::new(None::<AppareilParcDto>);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().parc_telephones().await }
    });
    let bloquer = Callback::new(move |_| {
        ouvert.set(false);
        let Some(a) = choisi.get_untracked() else {
            ecriture.manque("Choisissez un appareil.");
            return;
        };
        ecriture.lancer(async move {
            let i = session::client().parc_telephone_perdu(a.id).await?;
            inventaire.set(Some(format!("{} : {}", a.personne, phrase_inventaire(&i))));
            Ok("Téléphone bloqué.".to_string())
        });
    });
    let effacer = Callback::new(move |_| {
        ouvert_effacer.set(false);
        let Some(a) = choisi.get_untracked() else {
            ecriture.manque("Choisissez un appareil.");
            return;
        };
        ecriture.lancer(async move {
            session::client().parc_effacer_personne(a.user_id).await?;
            Ok(format!("Effacement demandé pour {} : il s'exécute à la prochaine ouverture de l'application.", a.personne))
        });
    });
    view! {
        <section class="classe-section" aria-labelledby="parc-titre">
            <h2 id="parc-titre">"Téléphones de l'établissement"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || inventaire.get().map(|m| view! { <Alerte niveau=Niveau::Info titre=m/> })}
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des téléphones…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(v)) if v.is_empty() => view! { <p class="texte-attenue">"Aucun téléphone enregistré."</p> }.into_any(),
                Some(Ok(v)) => view! {
                    <ul class="ui-liste">
                        {v.into_iter().map(|a| {
                            let (pour_bloquer, pour_effacer) = (a.clone(), a.clone());
                            let actif = a.revoque_le.is_none();
                            let etat = if !actif {
                                "Bloqué".to_string()
                            } else if a.purge_en_attente {
                                "Effacement demandé, pas encore confirmé".to_string()
                            } else {
                                format!("{} donnée(s) hors ligne autorisée(s)", a.baux_actifs)
                            };
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{format!("{} — {}", a.personne, a.nom)}</span>
                                        <span class="ui-liste__detail">{format!("Vu le {} · {}", quand(a.derniere_vue_le), etat)}</span>
                                        {actif.then(|| view! {
                                            <div>
                                                <Bouton variante=Variante::Secondaire
                                                    desactive=Signal::derive(move || ecriture.en_cours.get())
                                                    on_click=Callback::new(move |_| { choisi.set(Some(pour_effacer.clone())); ouvert_effacer.set(true); })>
                                                    "Effacer les données"
                                                </Bouton>
                                                " "
                                                <Bouton variante=Variante::Danger
                                                    desactive=Signal::derive(move || ecriture.en_cours.get())
                                                    on_click=Callback::new(move |_| { choisi.set(Some(pour_bloquer.clone())); ouvert.set(true); })>
                                                    "Perdu ou volé"
                                                </Bouton>
                                            </div>
                                        })}
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <Confirmation ouvert=ouvert id="parc-perdu" titre="Bloquer ce téléphone ?"
                message="La personne est déconnectée de ce téléphone. Les données hors ligne s'effacent au prochain contact."
                libelle_confirmer="Bloquer" danger=true on_confirmer=bloquer/>
            <Confirmation ouvert=ouvert_effacer id="parc-effacer" titre="Effacer les données de ses téléphones ?"
                message="Les données gardées hors ligne par tous les téléphones de cette personne seront effacées. Elle reste connectée."
                libelle_confirmer="Effacer" on_confirmer=effacer/>
        </section>
    }
}

fn duree_lisible(min: i32) -> String {
    if min % (24 * 60) == 0 {
        format!("{} j", min / (24 * 60))
    } else if min % 60 == 0 {
        format!("{} h", min / 60)
    } else {
        format!("{min} min")
    }
}

#[component]
fn SectionDurees() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().profils_hors_ligne().await }
    });
    view! {
        <section class="classe-section" aria-labelledby="parc-durees-titre">
            <h2 id="parc-durees-titre">"Données gardées hors ligne"</h2>
            <p>"Chaque donnée a une durée maximale. Vous pouvez la raccourcir (en heures) ou l'interdire, jamais l'allonger."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des durées…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(v)) => view! {
                    <ul class="ui-liste">
                        {v.into_iter().map(|p| view! { <LigneDuree p=p ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneDuree(p: ProfilHorsLigneDto, ecriture: Ecriture) -> impl IntoView {
    let heures = RwSignal::new(
        p.duree_max_min
            .map(|m| (m / 60).to_string())
            .unwrap_or_default(),
    );
    let code = StoredValue::new(p.profil.clone());
    let desactive = p.desactive;
    let regler = move |couper: bool| {
        let saisie = heures.get_untracked().trim().to_string();
        let duree = if saisie.is_empty() {
            None
        } else {
            saisie
                .parse::<i32>()
                .ok()
                .filter(|h| *h > 0)
                .map(|h| h * 60)
        };
        ecriture.lancer(async move {
            if !saisie.is_empty() && duree.is_none() {
                return Err(ent_web_api::ApiError::Invalide(
                    "Saisissez un nombre d'heures entier, ou laissez vide.".into(),
                ));
            }
            session::client()
                .regler_profil_hors_ligne(&ProfilReglageSaisieDto {
                    profil: code.get_value(),
                    duree_max_min: duree,
                    desactive: couper,
                })
                .await?;
            Ok("Réglage enregistré.".to_string())
        });
    };
    let id = format!("duree-{}", p.profil.replace('.', "-"));
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{p.libelle.clone()}</span>
                <span class="ui-liste__detail">
                    {format!("Maximum {}{}", duree_lisible(p.plafond_min), if desactive { " · interdit sur les téléphones" } else { "" })}
                </span>
                <ChampTexte id=id libelle="Durée en heures (vide : maximum)" valeur=heures/>
                <div>
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| regler(desactive))>"Enregistrer"</Bouton>
                    " "
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| regler(!desactive))>
                        {if desactive { "Autoriser" } else { "Interdire" }}
                    </Bouton>
                </div>
            </div>
        </li>
    }
}
