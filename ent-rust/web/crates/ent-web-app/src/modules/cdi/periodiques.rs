//! **Périodiques** (socle 45, lot BIB5) : abonnements, bulletinage numéro par numéro, manquants et réclamations.
//! Un abonnement se renouvelle par décision, jamais tacitement.

use ent_types::cdi_periodiques::*;
use ent_web_ui::{
    Bouton, ChampTexte, Confirmation, EtatVide, Selection, Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{
    centimes_saisis, date_saisie, gestes_numero, lettres_reclamation, libelle_etat_numero,
};
use super::options_de;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;

#[component]
pub fn Periodiques(cataloguer: bool) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    // Rayon des numéros reçus, commun à toute la page ; vide : le numéro n'est pas mis au prêt.
    let rayon = RwSignal::new(String::new());
    let lieux = LocalResource::new(|| async {
        session::client()
            .cdi_localisations()
            .await
            .map(|l| {
                l.into_iter()
                    .map(|x| (x.id.to_string(), x.libelle))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {cataloguer.then(|| view! {
            {move || lieux.get().map(|l| view! {
                <Selection id="cdi-per-rayon" libelle="Mettre les numéros reçus au prêt dans" valeur=rayon
                    options={std::iter::once((String::new(), "Ne pas créer d'exemplaire".to_string())).chain(l).collect::<Vec<_>>()}/>
            })}
        })}
        <ATraiter ecriture=ecriture version=version rayon=rayon/>
        <Abonnements cataloguer=cataloguer ecriture=ecriture version=version rayon=rayon/>
        {cataloguer.then(|| view! { <NouvelAbonnement ecriture=ecriture/> })}
    }
}

#[component]
fn LigneNumero(n: NumeroCdiDto, ecriture: Ecriture, rayon: RwSignal<String>) -> impl IntoView {
    let id = n.id;
    let mut texte = format!(
        "{} · {} · attendu le {} · {}",
        n.titre,
        n.libelle,
        date_longue(n.date_prevue),
        libelle_etat_numero(&n.etat)
    );
    if n.en_retard {
        texte.push_str(" · en retard");
    }
    if let Some(d) = n.reclame_le {
        texte.push_str(&format!(
            " · {} réclamation(s), la dernière le {}",
            n.nb_reclamations,
            date_longue(d)
        ));
    }
    if let Some(c) = &n.code_barres {
        texte.push_str(&format!(" · exemplaire {c}"));
    }
    if n.a_desherber {
        texte.push_str(" · conservation dépassée : désherbage proposé");
    }
    let qui = format!("{} {}", n.titre, n.libelle);
    // Un numéro au fonds se dépouille : ses articles deviennent des notices que la recherche trouve.
    let au_fonds = n.code_barres.is_some();
    let depouiller = RwSignal::new(false);
    // Un numéro déjà au fonds ne s'annule pas d'ici.
    let gestes = gestes_numero(&n.etat)
        .iter()
        .filter(|(code, _)| !(*code == "attendu" && n.code_barres.is_some()));
    view! {
        <li class="voy-ligne">
            <span>{texte}</span>
            {gestes.map(|(code, libelle)| {
                let action = code.to_string();
                let libelle: &'static str = libelle;
                view! {
                    <Bouton variante=Variante::Secondaire
                        libelle_accessible=format!("{libelle} : {qui}")
                        on_click=Callback::new(move |_| {
                            let b = BulletinageCdi {
                                action: action.clone(),
                                localisation_id: rayon.get_untracked().parse().ok(),
                            };
                            ecriture.lancer(async move {
                                let r = session::client().cdi_bulletiner(id, &b).await?;
                                Ok(r.avertissement.unwrap_or_else(|| "Numéro mis à jour.".to_string()))
                            });
                        })>{libelle}</Bouton>
                }
            }).collect_view()}
            {au_fonds.then(|| view! {
                <Bouton variante=Variante::Discret libelle_accessible=format!("Articles de {}", n.libelle)
                    on_click=Callback::new(move |_| depouiller.update(|o| *o = !*o))>"Articles"</Bouton>
                {move || depouiller.get().then(|| view! { <Articles numero=id/> })}
            })}
        </li>
    }
}

#[component]
fn Articles(numero: uuid::Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_articles(numero).await }
    });
    let moteur = crate::noyau::coquille::use_droits_moteur();
    let titre = RwSignal::new(String::new());
    let nom = RwSignal::new(String::new());
    let prenom = RwSignal::new(String::new());
    let ajouter = Callback::new(move |_| {
        let b = ArticleCdiBody {
            titre: titre.get_untracked(),
            auteur_nom: Some(nom.get_untracked()),
            auteur_prenom: Some(prenom.get_untracked()),
            resume: None,
        };
        ecriture.lancer(async move {
            session::client().cdi_ajouter_article(numero, &b).await?;
            titre.set(String::new());
            nom.set(String::new());
            prenom.set(String::new());
            Ok("Article ajouté au catalogue.".to_string())
        });
    });
    view! {
        <div>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <p>"Chargement des articles…"</p> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|a| view! {
                        <li>{if a.auteurs.is_empty() { a.titre } else { format!("{}, {}", a.titre, a.auteurs) }}</li>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
            {move || moteur.get().a("cdi.cataloguer").then(|| view! {
                <ChampTexte id=format!("cdi-art-titre-{numero}") libelle="Titre de l'article" valeur=titre/>
                <ChampTexte id=format!("cdi-art-nom-{numero}") libelle="Nom de l'auteur (facultatif)" valeur=nom/>
                <ChampTexte id=format!("cdi-art-prenom-{numero}") libelle="Prénom (facultatif)" valeur=prenom/>
                <Bouton variante=Variante::Secondaire on_click=ajouter>"Ajouter l'article"</Bouton>
            })}
        </div>
    }
}

#[component]
fn ATraiter(ecriture: Ecriture, version: RwSignal<u32>, rayon: RwSignal<String>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_numeros_a_traiter().await }
    });
    view! {
        <section aria-labelledby="cdi-per-attente">
            <h3 id="cdi-per-attente" class="vs-section-titre">"Numéros en souffrance"</h3>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien en retard" message="Aucun numéro manquant ni réclamé."/> }.into_any(),
                Some(Ok(l)) => {
                    let lettres = lettres_reclamation(&l);
                    view! {
                        <ul class="voy-liste voy-liste--simple">
                            {l.into_iter().map(|n| view! { <LigneNumero n=n ecriture=ecriture rayon=rayon/> }).collect_view()}
                        </ul>
                        {lettres.into_iter().enumerate().map(|(i, (fournisseur, texte))| {
                            let valeur = RwSignal::new(texte);
                            view! {
                                <ZoneTexte id=format!("cdi-reclamation-{i}") libelle=format!("Réclamation à copier : {fournisseur}") valeur=valeur/>
                            }
                        }).collect_view()}
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn Abonnements(
    cataloguer: bool,
    ecriture: Ecriture,
    version: RwSignal<u32>,
    rayon: RwSignal<String>,
) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_abonnements().await }
    });
    let choisi = RwSignal::new(None::<Uuid>);
    view! {
        <section aria-labelledby="cdi-per-abos">
            <h3 id="cdi-per-abos" class="vs-section-titre">"Abonnements"</h3>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des abonnements…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun abonnement" message="Cataloguez la revue (nature « périodique »), puis saisissez son abonnement."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|a| {
                            let id = a.id;
                            let mut texte = format!("{} · du {} au {}", a.titre, date_longue(a.du), date_longue(a.au));
                            if let Some(f) = &a.fournisseur {
                                texte.push_str(&format!(" · {f}"));
                            }
                            if let Some(c) = a.cout_centimes {
                                texte.push_str(&format!(" · {},{:02} €", c / 100, c % 100));
                            }
                            match a.decision.as_deref() {
                                Some("renouvele") => texte.push_str(" · renouvelé"),
                                Some(_) => texte.push_str(" · non renouvelé"),
                                None if a.a_decider => texte.push_str(" · renouvellement à décider"),
                                None => {}
                            }
                            texte.push_str(&format!(" · {} en retard, {} manquant(s) ou réclamé(s)", a.en_retard, a.manquants));
                            let decider = cataloguer && a.decision.is_none();
                            view! {
                                <li class="voy-ligne">
                                    <span>{texte}</span>
                                    <Bouton variante=Variante::Secondaire libelle_accessible=format!("Numéros de {}", a.titre)
                                        on_click=Callback::new(move |_| choisi.set(Some(id)))>"Numéros"</Bouton>
                                    {move || (choisi.get() == Some(id)).then(|| view! {
                                        <Numeros id=id ecriture=ecriture version=version rayon=rayon/>
                                        {decider.then(|| view! { <Decision id=id ecriture=ecriture/> })}
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Numeros(
    id: Uuid,
    ecriture: Ecriture,
    version: RwSignal<u32>,
    rayon: RwSignal<String>,
) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_numeros(id).await }
    });
    let libelle = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let ajouter = move |_| {
        let Some(date_prevue) = date_saisie(&date.get_untracked()) else {
            ecriture
                .erreur
                .set(Some("Indiquez la date prévue du numéro.".into()));
            return;
        };
        let n = AjoutNumeroCdi {
            libelle: libelle.get_untracked(),
            date_prevue,
        };
        ecriture.lancer(async move {
            session::client().cdi_ajouter_numero(id, &n).await?;
            libelle.try_set(String::new());
            Ok("Numéro ajouté.".to_string())
        });
    };
    view! {
        <div>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des numéros…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple" aria-label="Numéros">
                        {l.into_iter().map(|n| view! { <LigneNumero n=n ecriture=ecriture rayon=rayon/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <div class="dis-ligne">
                <ChampTexte id=format!("cdi-num-libelle-{id}") libelle="Numéro hors calendrier" valeur=libelle/>
                <ChampTexte id=format!("cdi-num-date-{id}") libelle="Attendu le" valeur=date genre="date"/>
            </div>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(ajouter)>"Ajouter ce numéro"</Bouton>
        </div>
    }
}

#[component]
fn Decision(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let fin = RwSignal::new(String::new());
    let cout = RwSignal::new(String::new());
    let arreter = RwSignal::new(false);
    let envoyer = move |d: DecisionAbonnementCdi| {
        ecriture.lancer(async move {
            session::client().cdi_decider_abonnement(id, &d).await?;
            Ok("Décision enregistrée.".to_string())
        });
    };
    let renouveler = move |_| {
        let Some(au) = date_saisie(&fin.get_untracked()) else {
            ecriture
                .erreur
                .set(Some("Indiquez la fin de la nouvelle période.".into()));
            return;
        };
        match centimes_saisis(&cout.get_untracked()) {
            Ok(cout_centimes) => envoyer(DecisionAbonnementCdi {
                renouveler: true,
                au: Some(au),
                cout_centimes,
            }),
            Err(m) => ecriture.erreur.set(Some(m)),
        }
    };
    view! {
        <div class="dis-ligne">
            <ChampTexte id=format!("cdi-ren-fin-{id}") libelle="Renouveler jusqu'au" valeur=fin genre="date"/>
            <ChampTexte id=format!("cdi-ren-cout-{id}") libelle="Nouveau coût (€, facultatif)" valeur=cout inputmode="decimal"/>
        </div>
        <Bouton variante=Variante::Primaire on_click=Callback::new(renouveler)>"Renouveler"</Bouton>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| arreter.set(true))>"Ne pas renouveler"</Bouton>
        <Confirmation ouvert=arreter id=format!("cdi-arret-{id}") titre="Ne pas renouveler ?"
            message="L'abonnement court jusqu'à son terme et ne sera pas reconduit."
            libelle_confirmer="Ne pas renouveler"
            on_confirmer=Callback::new(move |_| {
                arreter.set(false);
                envoyer(DecisionAbonnementCdi { renouveler: false, au: None, cout_centimes: None });
            })/>
    }
}

#[component]
fn NouvelAbonnement(ecriture: Ecriture) -> impl IntoView {
    let revues = LocalResource::new(|| async {
        session::client()
            .cdi_notices("", "periodique", false, 100, 0)
            .await
            .map(|l| {
                l.into_iter()
                    .map(|n| (n.id.to_string(), n.titre))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    });
    let revue = RwSignal::new(String::new());
    let fournisseur = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let periodicite = RwSignal::new("mensuel".to_string());
    let premier = RwSignal::new(String::new());
    let premier_numero = RwSignal::new(String::new());
    let cout = RwSignal::new(String::new());
    let conservation = RwSignal::new("24".to_string());
    let creer = move |_| {
        let lu = (|| -> Result<NouvelAbonnementCdi, String> {
            let notice_id = revue
                .get_untracked()
                .parse::<Uuid>()
                .map_err(|_| "Choisissez la revue.".to_string())?;
            let du = date_saisie(&du.get_untracked()).ok_or("Indiquez le début.")?;
            let au = date_saisie(&au.get_untracked()).ok_or("Indiquez la fin.")?;
            let numero = premier_numero.get_untracked();
            let premier_numero = match numero.trim() {
                "" => None,
                n => Some(
                    n.parse::<i32>()
                        .map_err(|_| "Numéro invalide.".to_string())?,
                ),
            };
            Ok(NouvelAbonnementCdi {
                notice_id,
                fournisseur: Some(fournisseur.get_untracked()),
                du,
                au,
                periodicite: periodicite.get_untracked(),
                premier_le: date_saisie(&premier.get_untracked()),
                premier_numero,
                cout_centimes: centimes_saisis(&cout.get_untracked())?,
                conservation_mois: conservation
                    .get_untracked()
                    .trim()
                    .parse::<i32>()
                    .map_err(|_| "Durée de conservation invalide.".to_string())?,
            })
        })();
        match lu {
            Ok(a) => ecriture.lancer_unique(
                "Vérifiez la liste des abonnements avant de recommencer.",
                async move {
                    session::client().cdi_creer_abonnement(&a).await?;
                    Ok("Abonnement enregistré.".to_string())
                },
            ),
            Err(m) => ecriture.erreur.set(Some(m)),
        }
    };
    view! {
        <section aria-labelledby="cdi-per-nouveau">
            <h3 id="cdi-per-nouveau" class="vs-section-titre">"Nouvel abonnement"</h3>
            {move || revues.get().map(|l| view! {
                <Selection id="cdi-abo-revue" libelle="Revue (notice de nature périodique)" valeur=revue
                    options={std::iter::once((String::new(), "Choisir…".to_string())).chain(l).collect::<Vec<_>>()}/>
            })}
            <div class="dis-ligne">
                <ChampTexte id="cdi-abo-fournisseur" libelle="Fournisseur" valeur=fournisseur/>
                <Selection id="cdi-abo-periodicite" libelle="Périodicité" valeur=periodicite options=options_de(&PERIODICITES, None)/>
                <ChampTexte id="cdi-abo-du" libelle="Du" valeur=du genre="date"/>
                <ChampTexte id="cdi-abo-au" libelle="Au" valeur=au genre="date"/>
                <ChampTexte id="cdi-abo-premier" libelle="Premier numéro attendu le (facultatif)" valeur=premier genre="date"/>
                <ChampTexte id="cdi-abo-numero" libelle="Son numéro (facultatif)" valeur=premier_numero inputmode="numeric"/>
                <ChampTexte id="cdi-abo-cout" libelle="Coût (€)" valeur=cout inputmode="decimal"/>
                <ChampTexte id="cdi-abo-conservation" libelle="Conservation des numéros (mois)" valeur=conservation genre="number"/>
            </div>
            <Bouton variante=Variante::Primaire on_click=Callback::new(creer)>"Enregistrer l'abonnement"</Bouton>
        </section>
    }
}
