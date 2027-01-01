//! Guichet financier : `/web/guichet` (`facturation.guichet`). Le payeur présent, ou authentifié, est cherché par
//! ses nom et prénom **complets** ; l'agent ne voit qu'**un** compte à la fois (solde, échéances, documents selon
//! son rôle), jamais un tableau d'impayés. Chaque recherche et chaque consultation est journalisée et comptée dans
//! le quota quotidien de l'agent : on le dit avant de chercher et on ne relance rien automatiquement.

use ent_web_api::finances_comptes_types::{GuichetCompteDto, GuichetPayeurDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{
    euros, libelle_statut_piece, libelle_type_piece, phrase_solde, valider_recherche, PREUVES,
};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::message_echec;
use crate::noyau::session;

pub const ADRESSE_GUICHET: &str = "/web/guichet";

#[component]
pub fn PageGuichet() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Guichet financier"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Guichet financier".to_string()
            sous_titre="Le solde, les échéances et les documents du payeur qui se présente. Un seul compte à la fois.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <crate::noyau::erreurs::ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let preuve = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let nom = RwSignal::new(String::new());
    let prenom = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let resultats = RwSignal::new(None::<Vec<GuichetPayeurDto>>);
    let compte = RwSignal::new(None::<GuichetCompteDto>);
    let refus = RwSignal::new(false);

    let reinitialiser = move |_: ()| {
        nom.set(String::new());
        prenom.set(String::new());
        resultats.set(None);
        compte.set(None);
        erreur.set(None);
        refus.set(false);
    };
    // Les erreurs de lecture se traduisent : 403 = pas de guichet pour ce profil, 429 = quota ou cadence.
    let traiter = move |e: ApiError| match e {
        ApiError::Interdit(_) => refus.set(true),
        autre => erreur.set(Some(message_echec(autre))),
    };
    let preuve_choisie = move || {
        let p = preuve.get_untracked();
        (!p.is_empty()).then_some(p)
    };
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if en_cours.get_untracked() {
            return;
        }
        let Some(p) = preuve_choisie() else {
            erreur.set(Some(
                "Indiquez d'abord comment le payeur est identifié.".to_string(),
            ));
            return;
        };
        let (n, pr) = match valider_recherche(&nom.get_untracked(), &prenom.get_untracked()) {
            Ok(v) => v,
            Err(m) => {
                erreur.set(Some(m));
                return;
            }
        };
        erreur.set(None);
        compte.set(None);
        en_cours.set(true);
        spawn_local(async move {
            match session::client().guichet_rechercher(&n, &pr, &p).await {
                Ok(l) => resultats.set(Some(l)),
                Err(e) => traiter(e),
            }
            en_cours.set(false);
        });
    };
    let ouvrir = Callback::new(move |id: Uuid| {
        if en_cours.get_untracked() {
            return;
        }
        let Some(p) = preuve_choisie() else {
            erreur.set(Some(
                "Indiquez d'abord comment le payeur est identifié.".to_string(),
            ));
            return;
        };
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            match session::client()
                .guichet_compte(id, &p, &motif.get_untracked())
                .await
            {
                Ok(c) => compte.set(Some(c)),
                Err(e) => traiter(e),
            }
            en_cours.set(false);
        });
    });
    let options: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
        .chain(
            PREUVES
                .iter()
                .map(|(c, l)| ((*c).to_string(), (*l).to_string())),
        )
        .collect();
    view! {
        {move || refus.get().then(|| view! {
            <Alerte niveau=Niveau::Info titre="Le guichet financier n'est pas ouvert à votre profil."/>
        })}
        <Alerte niveau=Niveau::Info titre="Avant de commencer">
            "Sans preuve d'identité, aucune information n'est donnée. Chaque recherche et chaque consultation est enregistrée et compte dans votre quota du jour."
        </Alerte>
        <form class="fgc-formulaire" on:submit=chercher novalidate=true>
            <Selection id="fgc-preuve" libelle="Comment le payeur est-il identifié ?" valeur=preuve options=options requis=true/>
            <ChampTexte id="fgc-nom" libelle="Nom complet du payeur" valeur=nom requis=true autocomplete="off"/>
            <ChampTexte id="fgc-prenom" libelle="Prénom complet du payeur" valeur=prenom requis=true autocomplete="off"
                aide="Nom et prénom entiers : une recherche partielle est refusée."/>
            <ChampTexte id="fgc-motif" libelle="Motif (seulement pour un compte protégé)" valeur=motif autocomplete="off"/>
            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire soumettre=true en_cours=en_cours>"Chercher"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(reinitialiser)>"Nouveau payeur"</Bouton>
            </div>
        </form>
        {move || match (compte.get(), resultats.get()) {
            (Some(c), _) => view! { <VueCompte c=c/> }.into_any(),
            (None, Some(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun compte trouvé" message="Aucun compte payeur ne correspond à ce nom et ce prénom. Vérifiez l'orthographe, ou orientez le payeur vers le secrétariat."/>
            }.into_any(),
            (None, Some(l)) => view! {
                <section class="fgc-section" aria-labelledby="fgc-resultats">
                    <h2 id="fgc-resultats" class="vs-section-titre">"Comptes trouvés"</h2>
                    <ul class="fgc-liste">
                        {l.into_iter().map(|r| {
                            let id = r.compte_id;
                            view! {
                                <li class="fgc-ligne">
                                    <strong>{r.libelle.clone()}</strong>
                                    <Bouton variante=Variante::Secondaire libelle_accessible=format!("Ouvrir le compte {}", r.libelle)
                                        on_click=Callback::new(move |_| ouvrir.run(id))>"Ouvrir le compte"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            (None, None) => ().into_any(),
        }}
    }
}

#[component]
fn VueCompte(c: GuichetCompteDto) -> impl IntoView {
    let phrase = phrase_solde(c.solde_centimes);
    let du = c.solde_centimes > 0;
    let sans_echeance = c.echeances.is_empty();
    view! {
        <section class="fgc-section" aria-labelledby="fgc-compte">
            <h2 id="fgc-compte" class="vs-section-titre">{c.libelle.clone()}</h2>
            <p class="fgc-solde">
                <Badge libelle=if du { "À payer" } else { "À jour" } ton=if du { TonEtat::Avertissement } else { TonEtat::Ok }/>
                " "{phrase}
            </p>
            {c.soldes_comptabilite.iter().map(|s| view! { <p>{crate::modules::finances::modele::phrase_solde_comptabilite(s)}</p> }).collect_view()}
            <h3 class="fgc-titre">"Échéances"</h3>
            {if sans_echeance {
                view! { <p class="texte-attenue">"Aucune échéance en cours."</p> }.into_any()
            } else {
                view! {
                    <table class="fgc-tableau">
                        <caption class="sr-only">"Échéances du compte"</caption>
                        <thead><tr>
                            <th scope="col">"Pièce"</th><th scope="col">"Échéance"</th>
                            <th scope="col">"Montant"</th><th scope="col">"Déjà réglé"</th>
                        </tr></thead>
                        <tbody>
                            {c.echeances.into_iter().map(|e| view! {
                                <tr>
                                    <td>{e.piece_numero}</td>
                                    <td>{e.date_echeance.format("%d/%m/%Y").to_string()}</td>
                                    <td>{euros(e.montant_centimes)}</td>
                                    <td>{euros(e.regle_centimes)}</td>
                                </tr>
                            }).collect_view()}
                        </tbody>
                    </table>
                }.into_any()
            }}
            <h3 class="fgc-titre">"Documents"</h3>
            {match c.documents {
                None => view! {
                    <p class="texte-attenue">"Les documents ne sont pas affichés à l'accueil : orientez le payeur vers le secrétariat."</p>
                }.into_any(),
                Some(d) if d.is_empty() => view! { <p class="texte-attenue">"Aucun document."</p> }.into_any(),
                Some(d) => view! {
                    <ul class="fgc-liste">
                        {d.into_iter().map(|x| view! {
                            <li class="fgc-ligne">
                                <span>{format!("{} {}", libelle_type_piece(&x.type_piece), x.numero)}</span>
                                <Badge libelle=libelle_statut_piece(&x.statut) ton=TonEtat::Neutre/>
                                <span>{euros(x.total_centimes)}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}
