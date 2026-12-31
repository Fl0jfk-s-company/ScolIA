//! `/web/rgpd/durees` : combien de temps chaque donnée est gardée. Les durées proposées s'appliquent telles quelles ou
//! s'ajustent entre les bornes légales, puis le délégué (ou le rôle désigné) les valide.

use ent_web_api::rgpd_conformite_types::{
    PolitiqueConservationDto, RegleConservationDto, StatutEtablissementBody, ValiderDureesBody,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, Niveau, Selection, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;

use super::modele::{
    aide_bornes, archivable, corps_duree, duree_lue, durees_a_valider, etat_regle,
    fiabilite_en_clair, options, phrase_a_venir, resume_duree, sort_en_clair, validable, STATUTS,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageDureesConservation() -> impl IntoView {
    let politique = LocalResource::new(|| async { session::client().durees_conservation().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| politique.refetch()));
    view! {
        <Title text="Durées de conservation"/>
        <EnTetePage
            surtitre="Protection des données".to_string()
            titre="Durées de conservation".to_string()
            sous_titre="ScolIA propose une durée pour chaque type de donnée. Valider une durée ne détruit rien ; les nettoyages automatiques déjà en place s'affichent avec la durée qu'ils appliquent.".to_string()
        />
        <p><a href="/web/rgpd">"Retour à la protection des données"</a></p>
        <div class="rgpd-retour"><RetourEcriture ecriture=ecriture/></div>
        {move || match politique.get() {
            None => view! { <Squelette lignes=8 libelle="Chargement des durées…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| politique.refetch())/>
            }.into_any(),
            Some(Ok(p)) => view! { <Politique p=p ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Politique(p: PolitiqueConservationDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let droit = move |a: &str| moteur.with(|m| m.a_etablissement(a));
    let proposer = droit("conservation.regles.proposer");
    let valider = droit("conservation.regles.valider");
    let gerer = droit("conformite.gerer");
    let codes = durees_a_valider(&p);
    let nb = codes.len();
    let codes = StoredValue::new(codes);
    let a_reprendre = proposer && !p.non_chargees.is_empty();
    let reprendre = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client()
                .durees_charger()
                .await
                .map(|_| "Durées proposées reprises.".to_string())
        })
    });
    let tout_valider = Callback::new(move |_| {
        ecriture.lancer(async move {
            let b = ValiderDureesBody {
                durees: codes.get_value(),
            };
            session::client()
                .durees_valider(&b)
                .await
                .map(|_| "Durées validées.".to_string())
        })
    });
    view! {
        <Alerte niveau=Niveau::Info titre=p.synthese>
            {(!p.dpo_nomme).then(|| view! {
                <p><a href="/web/parametres/etablissement">"Désigner le délégué à la protection des données"</a></p>
            })}
            {(!valider).then(|| view! {
                <p>"La validation revient au délégué, ou au rôle que vous choisissez dans « Rôles et droits »."</p>
            })}
        </Alerte>
        <StatutEtablissement profil=p.profil gerer=gerer ecriture=ecriture/>
        <div class="rgpd-carte__actions">
            {a_reprendre.then(|| view! {
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=reprendre>
                    "Reprendre les durées proposées"
                </Bouton>
            })}
            {(valider && nb > 0).then(|| view! {
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=tout_valider>
                    {format!("Valider les {nb} durées en attente")}
                </Bouton>
            })}
        </div>
        <section class="classe-section" aria-labelledby="dur-liste">
            <h2 id="dur-liste">"Types de données"</h2>
            {p.regles.into_iter().map(|r| view! {
                <Regle r=r proposer=proposer valider=valider ecriture=ecriture/>
            }).collect_view()}
        </section>
    }
}

#[component]
fn StatutEtablissement(profil: String, gerer: bool, ecriture: Ecriture) -> impl IntoView {
    let initial = StoredValue::new(profil.clone());
    let statut = RwSignal::new(profil);
    let enregistrer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let b = StatutEtablissementBody {
                profil: statut.get_untracked(),
            };
            session::client()
                .conformite_statut(&b)
                .await
                .map(|_| "Statut enregistré.".to_string())
        })
    });
    view! {
        <div class="rgpd-ligne">
            <Selection id="dur-statut" libelle="Statut de l'établissement" valeur=statut options=options(STATUTS)
                aide="Il fixe certaines durées et le visa du service d'archives." desactive=Signal::stored(!gerer)/>
            {gerer.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=enregistrer>
                    {move || if statut.get() == initial.get_value() { "Confirmer" } else { "Enregistrer" }}
                </Bouton>
            })}
        </div>
    }
}

fn mois(m: Option<i32>) -> String {
    m.map(|n| n.to_string()).unwrap_or_default()
}

#[component]
fn Regle(
    r: RegleConservationDto,
    proposer: bool,
    valider: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let (etat, ton) = etat_regle(&r);
    let archive = archivable(&r);
    let resume = resume_duree(r.utilite_mois, r.intermediaire_mois, archive);
    let a_venir = r.a_venir.as_ref().map(phrase_a_venir);
    let nettoyages = r.nettoyages.clone();
    let changement = r.proposition.as_ref().map(|p| {
        let motif = p
            .motif
            .as_ref()
            .map(|m| format!(" ({m})"))
            .unwrap_or_default();
        format!(
            "Nouvelle durée proposée : {}{motif}. L'ancienne s'applique jusqu'à la validation.",
            resume_duree(p.utilite_mois, p.intermediaire_mois, archive)
        )
    });
    let base = r
        .proposition
        .as_ref()
        .map_or((r.utilite_mois, r.intermediaire_mois), |p| {
            (p.utilite_mois, p.intermediaire_mois)
        });
    let utilite = RwSignal::new(mois(base.0));
    let intermediaire = RwSignal::new(mois(base.1));
    let motif = RwSignal::new(String::new());
    let a_valider = valider && validable(&r);
    let sr = StoredValue::new(r.clone());
    let ajuster = move || {
        let corps = sr.with_value(|r| {
            corps_duree(
                r,
                &utilite.get_untracked(),
                &intermediaire.get_untracked(),
                &motif.get_untracked(),
            )
        });
        match corps {
            Err(m) => ecriture.erreur.set(Some(m)),
            Ok(b) => ecriture.lancer(async move {
                session::client()
                    .durees_ajuster(&sr.with_value(|r| r.categorie.clone()), &b)
                    .await
                    .map(|_| "Durée enregistrée.".to_string())
            }),
        }
    };
    let valider_une = Callback::new(move |_| {
        ecriture.lancer(async move {
            let b = ValiderDureesBody {
                durees: vec![sr.with_value(duree_lue)],
            };
            session::client()
                .durees_valider(&b)
                .await
                .map(|_| "Durée validée.".to_string())
        })
    });
    let id = r.categorie.replace('.', "-");
    let explication = RwSignal::new(None::<String>);
    let expliquer = Callback::new(move |_| {
        // Une lecture : pas de rechargement de la page, qui refermerait la carte ouverte.
        let code = sr.with_value(|r| r.categorie.clone());
        spawn_local(async move {
            match session::client().pourquoi_garde_t_on(&code).await {
                Ok(e) => {
                    let _ = explication.try_set(Some(e.texte));
                }
                Err(e) => ecriture.erreur.set(Some(message_echec(e))),
            }
        });
    });
    let b = r.bornes;
    view! {
        <details class="rgpd-carte">
            <summary>
                {r.libelle}" : "{resume}" "<Badge libelle=etat ton=ton/>
            </summary>
            {changement.map(|c| view! { <Alerte niveau=Niveau::Info titre=c/> })}
            {a_venir.map(|c| view! { <Alerte niveau=Niveau::Info titre=c/> })}
            <dl class="rgpd-definitions">
                <dt>"À partir de"</dt><dd>{r.fait_generateur}</dd>
                <dt>"Ensuite"</dt><dd>{sort_en_clair(&r.sort_final)}</dd>
                <dt>"Source"</dt><dd>{format!("{} ({})", r.source, fiabilite_en_clair(&r.fiabilite).to_lowercase())}</dd>
                {(!nettoyages.is_empty()).then(|| view! {
                    <dt>"Nettoyage automatique"</dt>
                    <dd><ul>{nettoyages.into_iter().map(|n| view! { <li>{n}</li> }).collect_view()}</ul></dd>
                })}
                {r.visa_exige.then(|| view! {
                    <dt>"Archives"</dt><dd>"Visa du service d'archives avant toute destruction"</dd>
                })}
                {r.motif_ajustement.map(|m| view! { <dt>"Votre choix"</dt><dd>{m}</dd> })}
            </dl>
            <div class="rgpd-carte__actions">
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=expliquer>
                    "Pourquoi la garde-t-on ?"
                </Bouton>
            </div>
            {move || explication.get().map(|t| view! { <p>{t}</p> })}
            {a_valider.then(|| view! {
                <div class="rgpd-carte__actions">
                    <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours
                        on_click=valider_une>
                        "Valider cette durée"
                    </Bouton>
                </div>
            })}
            {proposer.then(|| view! {
                <form class="rgpd-formulaire" on:submit=move |ev| { ev.prevent_default(); ajuster(); }>
                    <ChampTexte id=format!("dur-{id}-utilite") libelle="Durée d'usage courant" valeur=utilite
                        inputmode="numeric" aide=aide_bornes(b.utilite_min, b.utilite_max)/>
                    {archive.then(|| view! {
                        <ChampTexte id=format!("dur-{id}-archive") libelle="Durée d'archive ensuite" valeur=intermediaire
                            inputmode="numeric" aide=aide_bornes(b.intermediaire_min, b.intermediaire_max)/>
                    })}
                    <ChampTexte id=format!("dur-{id}-motif") libelle="Pourquoi changer" valeur=motif requis=true/>
                    <div class="rgpd-carte__actions">
                        <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>
                            "Changer la durée"
                        </Bouton>
                    </div>
                </form>
            })}
        </details>
    }
}
