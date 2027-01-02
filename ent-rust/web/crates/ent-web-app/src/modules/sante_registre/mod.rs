//! Registre des mouvements et fermetures de l'infirmerie (socle 34, lot S2a, écrans SW2) : `/web/sante/registre`.
//! Registre : qui, quand, d'où, comment c'est fini, corrections visibles ; jamais de motif ni de soin. Fermetures :
//! déclarer (motif, fin prévue) et rouvrir. Droits, cercle de soins et N-0 : décidés par le serveur ; les données de
//! santé ne sont affichées qu'à l'écran. Export CSV d'inspection et correction d'un mouvement (motif, visible).

pub mod modele;

use ent_web_api::{DeclarationInfirmerie, EtatFermetures, InfoFamille, LigneRegistre};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::aujourdhui;
use modele::{
    arrivee_secours_a_noter, date_heure, debut_par_defaut, detail_ligne, fin_prevue,
    heure_arrivee_secours, libelle_motif, motif_choisi, options_corrections, options_motifs,
    periode_fermeture, peut_rouvrir, ton_ligne, valider_correction, valider_periode,
};

#[component]
pub fn PageRegistreSante() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Registre de l'infirmerie"/>
        <EnTetePage
            surtitre="Santé".to_string()
            titre="Registre de l'infirmerie".to_string()
            sous_titre="Mouvements et urgences, fermetures de l'infirmerie. Aucun motif ni soin n'est consigné.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel
                || !(moteur.get().peut_lire_registre_sante() || moteur.get().peut_fermer_infirmerie()) => {
                view! { <AccesRefuse message="Cette page est réservée aux soignants du cercle de soins et à la direction."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Registre/> }.into_any(),
        }}
    }
}

#[component]
fn Registre() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || moteur.get().peut_fermer_infirmerie().then(|| view! { <Fermetures ecriture=ecriture version=version/> })}
        {move || moteur.get().peut_fermer_infirmerie().then(|| view! { <DeclarationInfos ecriture=ecriture version=version/> <AvisFamilles ecriture=ecriture version=version/> })}
        {move || moteur.get().peut_lire_registre_sante().then(|| view! { <Mouvements ecriture=ecriture version=version/> })}
    }
}

// ── Fermetures ─────────────────────────────────────────────────────────────────────────────────

#[component]
fn Fermetures(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let etat = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().sante_etat_fermetures().await }
    });
    view! {
        <section class="srg-section" aria-labelledby="srg-fermetures">
            <h2 id="srg-fermetures" class="vs-section-titre">"Fermeture de l'infirmerie"</h2>
            {move || match etat.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/> }.into_any(),
                Some(Ok(e)) => view! { <EtatEtFormulaire etat=e ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn EtatEtFormulaire(etat: EtatFermetures, ecriture: Ecriture) -> impl IntoView {
    let a_rouvrir = RwSignal::new(None::<uuid::Uuid>);
    let ouvert = RwSignal::new(false);
    let rouvrir = Callback::new(move |_| {
        if let Some(id) = a_rouvrir.get_untracked() {
            ecriture.lancer(async move {
                session::client().sante_rouvrir_infirmerie(id).await?;
                Ok("Infirmerie rouverte.".to_string())
            });
        }
    });
    let en_cours = peut_rouvrir(&etat).cloned();
    let a_venir = etat.fermetures_a_venir.clone();
    view! {
        <div class="srg-etat">
            {if etat.ouverte {
                view! { <Badge libelle="Infirmerie ouverte" ton=TonEtat::Ok/> }.into_any()
            } else {
                view! { <Badge libelle="Infirmerie fermée" ton=TonEtat::Mal/> }.into_any()
            }}
            {en_cours.map(|f| {
                let id = f.id;
                view! {
                    <p>{format!("{} : {}", libelle_motif(&f.motif), periode_fermeture(&f))}</p>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| { a_rouvrir.set(Some(id)); ouvert.set(true); })>"Rouvrir l'infirmerie"</Bouton>
                }
            })}
            {(!a_venir.is_empty()).then(|| view! {
                <h3 class="srg-titre">"Fermetures à venir"</h3>
                <ul class="srg-liste">
                    {a_venir.into_iter().map(|f| view! {
                        <li class="srg-ligne">{format!("{} : {}", libelle_motif(&f.motif), periode_fermeture(&f))}</li>
                    }).collect_view()}
                </ul>
            })}
        </div>
        <Declaration ecriture=ecriture/>
        <ConfirmationDetaillee
            ouvert=ouvert
            id="srg-rouvrir"
            titre="Rouvrir l'infirmerie"
            message="Rouvrir l'infirmerie maintenant ? Une fermeture ne se rouvre qu'une fois."
            libelle_confirmer="Rouvrir"
            danger=false
            on_confirmer=rouvrir
        />
    }
}

#[component]
fn Declaration(ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let m = motif.get_untracked();
        match (motif_choisi(&m), fin_prevue(&fin.get_untracked())) {
            (Err(e), _) | (_, Err(e)) => erreur.set(Some(e.to_string())),
            (Ok(m), Ok(f)) => {
                erreur.set(None);
                let m = m.to_string();
                ecriture.lancer(async move {
                    session::client().sante_fermer_infirmerie(&m, f).await?;
                    Ok("Fermeture déclarée.".to_string())
                });
            }
        }
    };
    let options: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
        .chain(options_motifs())
        .collect();
    view! {
        <form class="srg-formulaire" on:submit=soumettre novalidate=true>
            <h3 class="srg-titre">"Déclarer une fermeture"</h3>
            <Selection id="srg-motif" libelle="Motif" valeur=motif options=options requis=true/>
            <ChampTexte id="srg-fin" libelle="Dernier jour (facultatif)" valeur=fin genre="date" aide="La fermeture commence maintenant ; sans date de fin, elle dure jusqu'à la réouverture."/>
            {move || erreur.get().map(|m| view! { <p class="srg-erreur" role="alert">{m}</p> })}
            <div class="srg-actions">
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Fermer l'infirmerie"</Bouton>
            </div>
        </form>
    }
}

// ── Registre ───────────────────────────────────────────────────────────────────────────────────

#[component]
fn Mouvements(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let periode = RwSignal::new(None::<(chrono::NaiveDate, chrono::NaiveDate)>);
    let erreur = RwSignal::new(None::<String>);
    // Le jour est posé après l'hydratation : aucune date dans le HTML rendu côté serveur.
    Effect::new(move |_| {
        if du.get_untracked().is_empty() && au.get_untracked().is_empty() {
            let j = aujourdhui();
            du.set(debut_par_defaut(j).to_string());
            au.set(j.to_string());
            periode.set(Some((debut_par_defaut(j), j)));
        }
    });
    let registre = LocalResource::new(move || {
        let _ = version.get();
        let p = periode.get();
        async move {
            match p {
                Some((d, a)) => session::client()
                    .sante_registre(Some(d), Some(a))
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    });
    let appliquer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_periode(&du.get_untracked(), &au.get_untracked()) {
            Ok(p) => {
                erreur.set(None);
                periode.set(Some(p));
            }
            Err(m) => erreur.set(Some(m)),
        }
    };
    let exporter = move |_: ()| {
        let Some((d, a)) = periode.get_untracked() else {
            ecriture.manque("Choisissez la période.");
            return;
        };
        ecriture.lancer(async move {
            let octets = session::client().sante_registre_export(d, a).await?;
            enregistrer_telechargement("registre-infirmerie.csv", "text/csv", &octets)
                .map_err(ent_web_api::ApiError::Invalide)?;
            Ok("Registre exporté.".to_string())
        });
    };
    view! {
        <section class="srg-section" aria-labelledby="srg-registre">
            <h2 id="srg-registre" class="vs-section-titre">"Registre des mouvements"</h2>
            <form class="srg-barre" on:submit=appliquer novalidate=true>
                <ChampTexte id="srg-du" libelle="Du" valeur=du genre="date"/>
                <ChampTexte id="srg-au" libelle="Au" valeur=au genre="date"/>
                <Bouton variante=Variante::Secondaire soumettre=true>"Afficher"</Bouton>
            </form>
            {move || erreur.get().map(|m| view! { <p class="srg-erreur" role="alert">{m}</p> })}
            {move || match registre.get() {
                None | Some(Ok(None)) => view! { <Squelette lignes=4 libelle="Chargement du registre…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| registre.refetch())/> }.into_any(),
                Some(Ok(Some(l))) if l.is_empty() => view! { <EtatVide titre="Aucun mouvement" message="Aucun mouvement sur cette période."/> }.into_any(),
                Some(Ok(Some(l))) => view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(exporter)>"Exporter la période (CSV)"</Bouton>
                    <ListeRegistre lignes=l ecriture=ecriture/>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ListeRegistre(lignes: Vec<LigneRegistre>, ecriture: Ecriture) -> impl IntoView {
    let corrige = use_droits_moteur()
        .get_untracked()
        .peut_saisir_registre_sante();
    view! {
        <ul class="srg-liste">
            {lignes.into_iter().map(|l| {
                let heure = l.arrivee_le.or(l.envoye_le).map(date_heure).unwrap_or_default();
                view! {
                    <li class="srg-ligne">
                        <div class="srg-ligne__tete">
                            <strong>{l.eleve_nom.clone()}</strong>
                            {l.classe.clone().map(|c| view! { <span>{c}</span> })}
                            <span class="texte-attenue">{heure}</span>
                            {l.urgent.then(|| view! { <Badge libelle="Urgent" ton=ton_ligne(&l)/> })}
                            {l.confidentiel.then(|| view! { <Badge libelle="Confidentiel" ton=TonEtat::Info/> })}
                            {l.a_valider.then(|| view! { <Badge libelle="À valider" ton=TonEtat::Avertissement/> })}
                            {l.annule.then(|| view! { <Badge libelle="Annulé" ton=TonEtat::Neutre/> })}
                            {(l.corrections > 0).then(|| view! { <Badge libelle=format!("{} correction(s)", l.corrections) ton=TonEtat::Neutre/> })}
                        </div>
                        <p class="texte-attenue">{detail_ligne(&l)}</p>
                        {(corrige && arrivee_secours_a_noter(&l)).then(|| view! { <ArriveeSecours id=l.id ecriture=ecriture/> })}
                        {(corrige && !l.annule).then(|| view! { <Correction id=l.id ecriture=ecriture/> })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

/// Heure d'arrivée des secours, après leur appel : notée une seule fois (le serveur refuse ensuite).
#[component]
fn ArriveeSecours(id: uuid::Uuid, ecriture: Ecriture) -> impl IntoView {
    let heure = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = Callback::new(
        move |_| match heure_arrivee_secours(&heure.get_untracked()) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok(h) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().sante_secours_arrives(id, Some(h)).await?;
                    Ok("Arrivée des secours notée.".to_string())
                });
            }
        },
    );
    view! {
        <div class="srg-formulaire">
            <ChampTexte id=format!("srg-secours-{id}") libelle="Heure d'arrivée des secours" valeur=heure genre="datetime-local"/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=envoyer>"Secours arrivés"</Bouton>
            {move || erreur.get().map(|m| view! { <p class="srg-erreur" role="alert">{m}</p> })}
        </div>
    }
}

/// Correction d'une heure ou annulation : le serveur garde la trace et refuse hors fenêtre.
#[component]
fn Correction(id: uuid::Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let champ = RwSignal::new(String::new());
    let heure = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = Callback::new(move |_| {
        match valider_correction(
            &champ.get_untracked(),
            &heure.get_untracked(),
            &motif.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok((c, v, m)) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .sante_corriger_mouvement(id, &c, v, &m)
                        .await?;
                    Ok("Correction enregistrée.".to_string())
                });
            }
        }
    });
    view! {
        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Corriger"</Bouton>
        {move || ouvert.get().then(|| view! {
            <div class="srg-formulaire">
                <Selection id=format!("srg-champ-{id}") libelle="Ce qui est corrigé" valeur=champ options=options_corrections()/>
                <ChampTexte id=format!("srg-heure-{id}") libelle="Heure exacte (rien pour une annulation)" valeur=heure genre="datetime-local"/>
                <ChampTexte id=format!("srg-motif-{id}") libelle="Motif (10 caractères au moins)" valeur=motif/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=envoyer>"Enregistrer la correction"</Bouton>
                {move || erreur.get().map(|m| view! { <p class="srg-erreur" role="alert">{m}</p> })}
            </div>
        })}
    }
}

// ── Déclaration de l'infirmerie (SAN-105) ──────────────────────────────────────────────────────

/// Lieu, horaires et téléphone de l'infirmerie, lus par tout le monde (l'astreinte : personnel seulement).
/// Rien n'est affiché tant que l'établissement n'a rien saisi.
#[component]
pub fn CarteInfirmerie() -> impl IntoView {
    let d = LocalResource::new(|| async { session::client().sante_declaration_infirmerie().await });
    view! {
        {move || d.get().and_then(Result::ok).map(|d| {
            let lignes: Vec<(&str, String)> = [
                ("Où", d.lieu),
                ("Horaires", d.horaires),
                ("Téléphone", d.telephone),
                ("En dehors des horaires", d.astreinte),
            ]
            .into_iter()
            .filter_map(|(l, v)| v.map(|v| (l, v)))
            .collect();
            (!lignes.is_empty()).then(|| view! {
                <ul class="srg-liste" aria-label="Infirmerie">
                    {lignes.into_iter().map(|(l, v)| view! { <li class="srg-ligne">{format!("{l} : {v}")}</li> }).collect_view()}
                </ul>
            })
        })}
    }
}

#[component]
fn DeclarationInfos(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let actuel = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().sante_declaration_infirmerie().await }
    });
    view! {
        <section class="srg-section" aria-labelledby="srg-declaration">
            <h2 id="srg-declaration" class="vs-section-titre">"Informations données aux familles et au personnel"</h2>
            {move || match actuel.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| actuel.refetch())/> }.into_any(),
                Some(Ok(d)) => view! { <SaisieDeclaration d=d ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

/// SAN-110 : quelles issues préviennent la famille (avis neutre, jamais de motif).
#[component]
fn AvisFamilles(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let actuel = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().sante_info_famille().await }
    });
    view! {
        {move || match actuel.get() {
            Some(Ok(v)) => view! { <SaisieAvisFamilles v=v ecriture=ecriture/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn SaisieAvisFamilles(v: InfoFamille, ecriture: Ecriture) -> impl IntoView {
    let rentre = RwSignal::new(v.rentre);
    let secours = RwSignal::new(v.secours);
    let retour = RwSignal::new(v.retour_classe);
    let enregistrer = Callback::new(move |_| {
        let n = InfoFamille {
            rentre: rentre.get_untracked(),
            secours: secours.get_untracked(),
            retour_classe: retour.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().sante_regler_info_famille(&n).await?;
            Ok("Réglage enregistré.".to_string())
        });
    });
    view! {
        <section class="srg-section" aria-labelledby="srg-avis">
            <h2 id="srg-avis" class="vs-section-titre">"Prévenir la famille après un passage"</h2>
            <p>"Avis neutre, sans motif. Jamais pour un passage confidentiel."</p>
            <Case id="srg-avis-rentre" libelle="Élève rentré (famille, transport, internat)" coche=rentre/>
            <Case id="srg-avis-secours" libelle="Secours appelés" coche=secours/>
            <Case id="srg-avis-retour" libelle="Retour en classe" coche=retour/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
        </section>
    }
}

#[component]
fn SaisieDeclaration(d: DeclarationInfirmerie, ecriture: Ecriture) -> impl IntoView {
    let lieu = RwSignal::new(d.lieu.unwrap_or_default());
    let horaires = RwSignal::new(d.horaires.unwrap_or_default());
    let telephone = RwSignal::new(d.telephone.unwrap_or_default());
    let astreinte = RwSignal::new(d.astreinte.unwrap_or_default());
    let enregistrer = Callback::new(move |_| {
        let plein = |s: RwSignal<String>| Some(s.get_untracked()).filter(|v| !v.trim().is_empty());
        let corps = DeclarationInfirmerie {
            lieu: plein(lieu),
            horaires: plein(horaires),
            telephone: plein(telephone),
            astreinte: plein(astreinte),
        };
        ecriture.lancer(async move {
            session::client().sante_declarer_infirmerie(&corps).await?;
            Ok("Informations enregistrées.".to_string())
        });
    });
    view! {
        <ChampTexte id="srg-lieu" libelle="Où" valeur=lieu aide="Bâtiment, étage, salle."/>
        <ChampTexte id="srg-horaires" libelle="Horaires" valeur=horaires/>
        <ChampTexte id="srg-telephone" libelle="Téléphone" valeur=telephone/>
        <ChampTexte id="srg-astreinte" libelle="En dehors des horaires (personnel seulement)" valeur=astreinte/>
        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
    }
}
