//! Socle 17, lot AN8 : écrire au titre des parents (mandat) ; côté direction, mandats, limites légales,
//! informations de partenaires et rubrique pastorale. Les droits sont jugés par le serveur.

use ent_types::publications::ConfirmationPublicationBody;
use ent_types::publications_an8::{
    ApercuRepresentantDto, MandatBody, PartenaireBody, PublicationRepresentantDto,
    RedactionRepresentantBody, SuspensionBody,
};
use ent_web_ui::{
    Bouton, Case, ChampTexte, EnTetePage, Selection, Squelette, Taille, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

const LIMITES: [(&str, &str); 6] = [
    ("injure", "Injure"),
    ("diffamation", "Diffamation"),
    ("vie_privee", "Atteinte à la vie privée"),
    ("commercial", "Caractère commercial"),
    ("politique", "Propagande politique"),
    ("laicite", "Atteinte à la laïcité"),
];

#[component]
pub fn PageRepresentants() -> impl IntoView {
    let mandats =
        LocalResource::new(|| async { session::client().mes_mandats_representant().await });
    let miennes =
        LocalResource::new(|| async { session::client().publications_representants(false).await });
    // Le serveur refuse ces deux lectures hors direction : la section reste alors absente.
    let tous_mandats =
        LocalResource::new(|| async { session::client().mandats_representants().await });
    let toutes =
        LocalResource::new(|| async { session::client().publications_representants(true).await });
    let classes = LocalResource::new(|| async { session::client().classes(aujourdhui()).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        miennes.refetch();
        tous_mandats.refetch();
        toutes.refetch();
    }));

    let mandat = RwSignal::new(String::new());
    let titre = RwSignal::new(String::new());
    let corps = RwSignal::new(String::new());
    let apercu: RwSignal<Option<(Uuid, ApercuRepresentantDto)>> = RwSignal::new(None);
    // Texte ou mandat changé après l'aperçu : on ne confirme que ce qu'on vient de voir.
    Effect::new(move |_| {
        mandat.track();
        titre.track();
        corps.track();
        apercu.set(None);
    });
    let preparer = move |_: ()| {
        let Ok(mandat_id) = Uuid::parse_str(&mandat.get_untracked()) else {
            ecriture.erreur.set(Some(
                "Choisissez au titre de quel mandat vous écrivez.".to_string(),
            ));
            return;
        };
        let body = RedactionRepresentantBody {
            mandat_id,
            titre: titre.get_untracked(),
            corps: corps.get_untracked(),
        };
        ecriture.lancer(async move {
            let cree = session::client()
                .creer_publication_representant(&body)
                .await?;
            if let Some(id) = cree
                .get("id")
                .and_then(|v| v.as_str())
                .and_then(|s| Uuid::parse_str(s).ok())
            {
                let a = session::client().apercu_representant(id).await?;
                apercu.set(Some((id, a)));
            }
            Ok(
                "Brouillon prêt : vérifiez le nombre de destinataires avant de publier."
                    .to_string(),
            )
        });
    };

    view! {
        <Title text="Parents et partenaires"/>
        <EnTetePage
            surtitre="Communication".to_string()
            titre="Représentants, associations, partenaires".to_string()
            sous_titre="Les publications de parents partent sans validation de fond, sous la responsabilité de leurs auteurs. Personne ne voit la liste des destinataires.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match mandats.get() {
            Some(Ok(l)) if !l.is_empty() => {
                let mut options = vec![(String::new(), "— Choisir —".to_string())];
                options.extend(l.into_iter().map(|m| {
                    let cible = m.classe.map(|c| format!("classe {c}")).unwrap_or_else(|| "tous les parents".to_string());
                    (m.id.to_string(), format!("{} ({cible})", m.organisation))
                }));
                view! {
                    <section class="ra-section">
                        <h2 class="vs-section-titre">"Écrire aux parents"</h2>
                        <Selection id="rep-mandat" libelle="Au titre de" valeur=mandat options=options/>
                        <ChampTexte id="rep-titre" libelle="Titre" valeur=titre requis=true/>
                        <ZoneTexte id="rep-corps" libelle="Texte" valeur=corps requis=true/>
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(preparer)>
                            "Voir le nombre de destinataires"
                        </Bouton>
                        {move || apercu.get().map(|(id, a)| {
                            let conf = ConfirmationPublicationBody {
                                empreinte: a.empreinte.clone(),
                                nb_destinataires: a.nb_destinataires,
                            };
                            view! {
                                <p role="status">{format!("{} parent(s) recevront cette publication.", a.nb_destinataires)}</p>
                                <Bouton
                                    variante=Variante::Primaire
                                    en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| {
                                        let conf = conf.clone();
                                        ecriture.lancer(async move {
                                            session::client().publier_representant(id, &conf).await?;
                                            titre.set(String::new());
                                            corps.set(String::new());
                                            apercu.set(None);
                                            Ok("Publication envoyée.".to_string())
                                        });
                                    })
                                >
                                    "Confirmer et publier"
                                </Bouton>
                            }
                        })}
                    </section>
                }.into_any()
            }
            None => view! { <Squelette lignes=2 libelle="Chargement de vos mandats…"/> }.into_any(),
            _ => ().into_any(),
        }}
        {move || match miennes.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="ra-section">
                    <h2 class="vs-section-titre">"Mes publications"</h2>
                    <ul class="jvs-liste">
                        {l.into_iter().map(|p| view! { <LigneMienne p=p ecriture=ecriture/> }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
        {move || match tous_mandats.get() {
            Some(Ok(l)) => view! {
                <section class="ra-section">
                    <h2 class="vs-section-titre">"Mandats"</h2>
                    <ul class="jvs-liste">
                        {l.into_iter().map(|m| {
                            let id = m.id;
                            let nom = m.titulaire.unwrap_or_default();
                            let cible = m.classe.map(|c| format!("classe {c}")).unwrap_or_else(|| "association".to_string());
                            view! {
                                <li class="jvs-ligne">
                                    <span>{format!("{nom} — {} ({cible})", m.organisation)}</span>
                                    <Bouton
                                        variante=Variante::Secondaire
                                        taille=Taille::Compacte
                                        en_cours=ecriture.en_cours
                                        libelle_accessible=format!("Retirer le mandat de {nom}")
                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().retirer_mandat_representant(id).await?;
                                            Ok("Mandat retiré.".to_string())
                                        }))
                                    >
                                        "Retirer"
                                    </Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
                <FormulaireMandat classes=classes ecriture=ecriture/>
                {move || match toutes.get() {
                    Some(Ok(l)) if !l.is_empty() => view! { <SectionLimites publications=l ecriture=ecriture/> }.into_any(),
                    _ => ().into_any(),
                }}
                <FormulairePartenaire ecriture=ecriture/>
                <section class="ra-section">
                    <h2 class="vs-section-titre">"Caractère propre"</h2>
                    <p class="texte-attenue">"Rubrique facultative, réservée aux établissements privés."</p>
                    <Bouton
                        variante=Variante::Secondaire
                        en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session::client().activer_pastorale().await?;
                            Ok("Rubrique Pastorale disponible.".to_string())
                        }))
                    >
                        "Activer la rubrique Pastorale"
                    </Bouton>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

fn etat_rep(p: &PublicationRepresentantDto) -> String {
    let base = match (p.statut.as_str(), p.suspendue) {
        (_, true) => "Suspendue".to_string(),
        ("publiee", _) => format!(
            "Publiée — {} destinataire(s), {}",
            p.nb_destinataires,
            p.nb_lues.map_or_else(
                || "moins de 5 lectures".to_string(),
                |n| format!("{n} lue(s)")
            )
        ),
        ("brouillon", _) => "Brouillon".to_string(),
        ("retiree", _) => "Retirée".to_string(),
        _ => "Terminée".to_string(),
    };
    match (&p.suspension_motif, p.suspendue) {
        (Some(m), true) => format!("{base} : {m}"),
        _ => base,
    }
}

#[component]
fn LigneMienne(p: PublicationRepresentantDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let retirable = matches!(p.statut.as_str(), "publiee" | "brouillon");
    let etat = etat_rep(&p);
    view! {
        <li class="jvs-ligne">
            <div><strong>{p.titre.clone()}</strong>" — "<span class="texte-attenue">{etat}</span></div>
            {retirable.then(|| view! {
                <Bouton
                    variante=Variante::Secondaire
                    taille=Taille::Compacte
                    en_cours=ecriture.en_cours
                    libelle_accessible=format!("Retirer {}", p.titre)
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().retirer_representant(id, "Retirée par son auteur").await?;
                        Ok("Publication retirée.".to_string())
                    }))
                >
                    "Retirer"
                </Bouton>
            })}
        </li>
    }
}

#[component]
fn SectionLimites(
    publications: Vec<PublicationRepresentantDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let limite = RwSignal::new("injure".to_string());
    let motif = RwSignal::new(String::new());
    let options = LIMITES
        .iter()
        .map(|(v, l)| (v.to_string(), l.to_string()))
        .collect::<Vec<_>>();
    view! {
        <section class="ra-section">
            <h2 class="vs-section-titre">"Publications de parents : limites légales"</h2>
            <p class="texte-attenue">
                "Aucune correction de fond. Une suspension invoque une limite légale ; si l'autorité académique, saisie, ne répond pas sous 7 jours, la diffusion reprend."
            </p>
            <Selection id="lim-type" libelle="Limite invoquée" valeur=limite options=options/>
            <ChampTexte id="lim-motif" libelle="Motif communiqué aux auteurs" valeur=motif/>
            <ul class="jvs-liste">
                {publications.into_iter().filter(|p| p.statut == "publiee").map(|p| {
                    let id = p.id;
                    let suspendue = p.suspendue;
                    let saisie = p.autorite_saisie_le.is_some();
                    let etat = etat_rep(&p);
                    let suite = move |s: &'static str| Callback::new(move |_: ()| ecriture.lancer(async move {
                        session::client().suite_suspension(id, s).await?;
                        Ok("Enregistré.".to_string())
                    }));
                    view! {
                        <li class="jvs-ligne">
                            <div>
                                <strong>{p.titre.clone()}</strong>
                                <span class="texte-attenue">{format!(" — {} · {etat}", p.organisation)}</span>
                                <p>{p.corps.clone()}</p>
                            </div>
                            <div class="ra-actions">
                                {(!suspendue).then(|| view! {
                                    <Bouton
                                        variante=Variante::Secondaire
                                        taille=Taille::Compacte
                                        en_cours=ecriture.en_cours
                                        libelle_accessible=format!("Suspendre {}", p.titre)
                                        on_click=Callback::new(move |_| {
                                            let b = SuspensionBody {
                                                limite: limite.get_untracked(),
                                                motif: motif.get_untracked(),
                                            };
                                            ecriture.lancer(async move {
                                                session::client().suspendre_representant(id, &b).await?;
                                                Ok("Publication suspendue.".to_string())
                                            });
                                        })
                                    >
                                        "Suspendre"
                                    </Bouton>
                                })}
                                {(suspendue && !saisie).then(|| view! {
                                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=suite("autorite")>
                                        "Saisir l'autorité académique"
                                    </Bouton>
                                })}
                                {(suspendue && saisie).then(|| view! {
                                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=suite("maintenir")>
                                        "L'autorité confirme la suspension"
                                    </Bouton>
                                })}
                                {suspendue.then(|| view! {
                                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=suite("lever")>
                                        "Lever la suspension"
                                    </Bouton>
                                })}
                            </div>
                        </li>
                    }
                }).collect_view()}
            </ul>
        </section>
    }
}

#[component]
fn FormulaireMandat(
    classes: LocalResource<Result<Vec<ent_web_api::ClasseApi>, ent_web_api::ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let email = RwSignal::new(String::new());
    let type_mandat = RwSignal::new("representant_classe".to_string());
    let classe = RwSignal::new(String::new());
    let organisation = RwSignal::new(String::new());
    view! {
        <section class="ra-section">
            <h2 class="vs-section-titre">"Nouveau mandat"</h2>
            <ChampTexte id="mdt-email" libelle="Adresse du compte parent" valeur=email genre="email"/>
            <Selection
                id="mdt-type"
                libelle="Mandat"
                valeur=type_mandat
                options=vec![
                    ("representant_classe".to_string(), "Représentant d'une classe (parents ayant accepté)".to_string()),
                    ("bureau_association".to_string(), "Bureau d'une association (tous les parents)".to_string()),
                ]
            />
            {move || (type_mandat.get() == "representant_classe").then(|| match classes.get() {
                Some(Ok(l)) => {
                    let mut options = vec![(String::new(), "— Choisir une classe —".to_string())];
                    options.extend(l.into_iter().map(|c| (c.id.to_string(), c.libelle)));
                    view! { <Selection id="mdt-classe" libelle="Classe" valeur=classe options=options/> }.into_any()
                }
                _ => view! { <Squelette lignes=1 libelle="Chargement des classes…"/> }.into_any(),
            })}
            <ChampTexte id="mdt-orga" libelle="Nom de l'organisation ou de la liste" valeur=organisation/>
            <Bouton
                variante=Variante::Primaire
                en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| {
                    let b = MandatBody {
                        email: email.get_untracked(),
                        type_mandat: type_mandat.get_untracked(),
                        classe_id: Uuid::parse_str(&classe.get_untracked()).ok(),
                        organisation: organisation.get_untracked(),
                    };
                    ecriture.lancer(async move {
                        session::client().creer_mandat_representant(&b).await?;
                        Ok("Mandat enregistré.".to_string())
                    });
                })
            >
                "Accorder le mandat"
            </Bouton>
        </section>
    }
}

#[component]
fn FormulairePartenaire(ecriture: Ecriture) -> impl IntoView {
    let nom = RwSignal::new(String::new());
    let titre = RwSignal::new(String::new());
    let corps = RwSignal::new(String::new());
    let commerciale = RwSignal::new(false);
    let avantage = RwSignal::new(false);
    view! {
        <section class="ra-section">
            <h2 class="vs-section-titre">"Information d'un partenaire"</h2>
            <p class="texte-attenue">
                "Le brouillon apparaît dans « Publications » : il se soumet puis se valide par une autre personne."
            </p>
            <ChampTexte id="par-nom" libelle="Partenaire" valeur=nom/>
            <ChampTexte id="par-titre" libelle="Titre" valeur=titre/>
            <ZoneTexte id="par-corps" libelle="Texte" valeur=corps/>
            <Case id="par-commerce" libelle="Il s'agit d'une offre commerciale" coche=commerciale/>
            <Case id="par-avantage" libelle="Avantage collectif décidé par la direction" coche=avantage/>
            <Bouton
                variante=Variante::Primaire
                en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| {
                    let b = PartenaireBody {
                        partenaire: nom.get_untracked(),
                        titre: titre.get_untracked(),
                        corps: corps.get_untracked(),
                        offre_commerciale: commerciale.get_untracked(),
                        avantage_collectif: avantage.get_untracked(),
                        avec_eleves: false,
                    };
                    ecriture.lancer(async move {
                        session::client().creer_information_partenaire(&b).await?;
                        Ok("Brouillon enregistré.".to_string())
                    });
                })
            >
                "Enregistrer le brouillon"
            </Bouton>
        </section>
    }
}
