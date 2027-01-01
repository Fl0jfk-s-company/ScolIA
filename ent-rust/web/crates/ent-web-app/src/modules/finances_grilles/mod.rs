//! **Grilles tarifaires** (socle 24, lot F3) : versions de grille d'une année, tarifs, contrôles
//! avant proposition, vote, mise en vigueur, correction, publication, et état des contributions
//! par nature légale.
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Versions, création, contributions, réglages | `/web/comptabilite/grilles` | lecture : `facturation.lire` ; écritures : le serveur décide |
//! | Une version (tarifs, contrôles, cycle de vie) | `/web/comptabilite/grilles/:id` | idem |
//!
//! Routes d'`ent-api` utilisées, inchangées : `/finances/grilles*`, `/finances/catalogue/articles`,
//! `/finances/contributions`. L'écran ne calcule ni droit ni montant : il propose les boutons qui
//! ont un sens selon le statut (`modele::actions_possibles`) et affiche le refus du serveur. Aucun
//! nom de personne : les grilles et les contributions sont des nombres. Logique pure : `modele.rs`.

mod hausse;
pub mod modele;
mod tranches;

use chrono::NaiveDate;
use ent_types::finances_grilles::{
    ArticleQualifieDto, ControlesGrilleDto, GrilleDetailDto, GrilleVersionDto,
    PublicationGrilleDto, TarifGrilleDto, TrancheQfDto,
};
use ent_web_api::finances_grilles::NouveauTarif;
use ent_web_api::types_finances_auto::{ChoixDto, ChoixTarifsDto, EffectifTarifDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, ChampTexte, Confirmation, EnTetePage, EtatVide,
    LienBouton, Niveau, Selection, Squelette, Statistique, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

use modele::{
    actions_possibles, annee_valide, centimes_depuis_saisie, euros, libelle_nature, libelle_statut,
    lien_telechargement, lire_date, optionnel, portee_avec_noms, tarifs_par_article,
    texte_obligatoire, titre_version, ton_statut,
};

const ADRESSE: &str = "/web/comptabilite/grilles";

// ═══════════════════════════════════ Liste des versions ═══════════════════════════════════

/// `/web/comptabilite/grilles`.
#[component]
pub fn PageGrilles() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    view! {
        <Title text="Grilles tarifaires"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Grilles tarifaires".to_string()
            sous_titre="Versions des tarifs de l'année : brouillon, proposition au vote, vote du conseil, mise en vigueur.".to_string()
        />
        {move || if moteur.get().peut_lire_facturation() {
            view! {
                <p>
                    <a href="/web/comptabilite/simulateur">"Simulateur de tarifs et familles types"</a>
                    " · "
                    <a href="/web/comptabilite/articles">"Articles et modèles"</a>
                </p>
                <SectionReglages/>
                <SectionVersions version=version/>
                <SectionContributions/>
            }.into_any()
        } else {
            view! {
                <AccesRefuse message="Les grilles tarifaires sont réservées à la comptabilité et à la direction."/>
            }.into_any()
        }}
    }
}

#[component]
fn SectionReglages() -> impl IntoView {
    let reglages = LocalResource::new(|| async { session::client().reglages_grilles().await });
    view! {
        {move || match reglages.get() {
            Some(Ok(r)) => view! {
                <section class="classe-section" aria-label="Points d'attention">
                    {r.alertes.into_iter().map(|a| view! {
                        <Alerte niveau=Niveau::Avertissement titre=a/>
                    }).collect_view()}
                    {(r.articles_non_qualifies > 0).then(|| view! {
                        <Alerte niveau=Niveau::Info titre=format!(
                            "{} article(s) actif(s) restent à qualifier (nature légale, TVA, unité).",
                            r.articles_non_qualifies
                        )/>
                    })}
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn SectionVersions(version: RwSignal<u32>) -> impl IntoView {
    let annee = RwSignal::new(String::new());
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let a = annee.get();
        async move {
            let a = a.trim().to_string();
            session::client()
                .grilles(annee_valide(&a).then_some(a.as_str()))
                .await
        }
    });
    view! {
        <section class="classe-section" aria-labelledby="grilles-titre">
            <h2 id="grilles-titre">"Versions"</h2>
            <ChampTexte id="grilles-annee" libelle="Filtrer par année" valeur=annee
                placeholder="2026-2027" aide="Format AAAA-AAAA ; vide : toutes les années."/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des grilles…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(v)) if v.is_empty() => view! {
                    <EtatVide titre="Aucune grille"
                        message="Créez la première version ci-dessous : vide, ou en copiant une année précédente."/>
                    <FormulaireCreation versions=v version=version/>
                }.into_any(),
                Some(Ok(v)) => view! {
                    <ul class="ui-liste">
                        {v.iter().map(ligne_version).collect_view()}
                    </ul>
                    <FormulaireCreation versions=v version=version/>
                }.into_any(),
            }}
        </section>
    }
}

fn ligne_version(v: &GrilleVersionDto) -> impl IntoView {
    let href = format!("{ADRESSE}/{}", v.id);
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre"><a href=href>{titre_version(v)}</a></span>
                <span class="ui-liste__detail">
                    <Badge libelle=libelle_statut(&v.statut).to_string() ton=ton_statut(&v.statut)/>
                </span>
                <span class="ui-liste__detail">
                    {format!("{} tarif(s), {} tranche(s)", v.nb_tarifs, v.nb_tranches)}
                    {v.en_vigueur_du.map(|d| format!(" — en vigueur depuis le {}", d.format("%d/%m/%Y")))}
                </span>
            </div>
        </li>
    }
}

#[component]
fn FormulaireCreation(versions: Vec<GrilleVersionDto>, version: RwSignal<u32>) -> impl IntoView {
    let annee = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let copie = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let mut options = vec![(String::new(), "Version vide".to_string())];
    options.extend(
        versions
            .iter()
            .map(|v| (v.id.to_string(), titre_version(v))),
    );
    let creer = Callback::new(move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let a = annee.get_untracked().trim().to_string();
        if !annee_valide(&a) {
            erreur.set(Some("Année scolaire au format AAAA-AAAA.".into()));
            return;
        }
        erreur.set(None);
        let l = optionnel(&libelle.get_untracked());
        let c = Uuid::parse_str(&copie.get_untracked()).ok();
        ecriture.lancer(async move {
            let v = session::client().creer_grille(&a, l.as_deref(), c).await?;
            Ok(format!("Version créée : {}.", titre_version(&v)))
        });
    });
    view! {
        <form on:submit=move |ev| creer.run(ev) novalidate=true>
            <h3>"Nouvelle version"</h3>
            <ChampTexte id="grille-nouvelle-annee" libelle="Année scolaire" valeur=annee requis=true
                placeholder="2027-2028" erreur=Signal::derive(move || erreur.get())/>
            <ChampTexte id="grille-nouvelle-libelle" libelle="Libellé (facultatif)" valeur=libelle/>
            <Selection id="grille-nouvelle-copie" libelle="Point de départ" valeur=copie options=options
                aide="Copier la version précédente évite de ressaisir les tarifs de l'année suivante."/>
            <Bouton soumettre=true variante=Variante::Primaire
                en_cours=Signal::derive(move || ecriture.en_cours.get())>
                "Créer la version"
            </Bouton>
            <RetourEcriture ecriture=ecriture/>
        </form>
    }
}

#[component]
fn SectionContributions() -> impl IntoView {
    let annee = RwSignal::new(String::new());
    let etat = LocalResource::new(move || {
        let a = annee.get().trim().to_string();
        async move {
            if annee_valide(&a) {
                session::client().contributions(&a).await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    view! {
        <section class="classe-section" aria-labelledby="contrib-titre">
            <h2 id="contrib-titre">"État des contributions"</h2>
            <p>"Total facturé par nature légale (R. 442-48), net des avoirs. Aucun nom : l'état peut être remis à l'inspection."</p>
            <ChampTexte id="contrib-annee" libelle="Année scolaire" valeur=annee placeholder="2026-2027"
                aide="Format AAAA-AAAA."/>
            {move || match etat.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de l'état…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/>
                }.into_any(),
                Some(Ok(None)) => view! {
                    <p class="texte-attenue">"Indiquez une année pour afficher l'état."</p>
                }.into_any(),
                Some(Ok(Some(e))) => {
                    let lien = lien_telechargement(&e.csv, "text/csv");
                    let nom = format!("contributions-{}.csv", e.annee_scolaire);
                    let total = euros(e.total_net_centimes);
                    let non_qualifies = e.articles_non_qualifies;
                    view! {
                        <div class="ui-grille-stats">
                            <Statistique libelle="Total net" valeur=Signal::derive(move || total.clone())/>
                            <Statistique libelle="Articles non qualifiés"
                                valeur=Signal::derive(move || non_qualifies.to_string())
                                ton={if non_qualifies > 0 { TonEtat::Avertissement } else { TonEtat::Ok }}/>
                        </div>
                        <table class="fin-tableau">
                            <caption>"Contributions par nature légale"</caption>
                            <thead><tr>
                                <th scope="col">"Nature"</th>
                                <th scope="col">"Facturé"</th>
                                <th scope="col">"Avoirs"</th>
                                <th scope="col">"Net"</th>
                                <th scope="col">"Lignes"</th>
                            </tr></thead>
                            <tbody>
                                {e.lignes.iter().map(|l| view! {
                                    <tr>
                                        <th scope="row">{libelle_nature(&l.nature_legale)}</th>
                                        <td>{euros(l.facture_centimes)}</td>
                                        <td>{euros(l.avoirs_centimes)}</td>
                                        <td>{euros(l.net_centimes)}</td>
                                        <td>{l.nb_lignes}</td>
                                    </tr>
                                }).collect_view()}
                            </tbody>
                        </table>
                        <p><a href=lien download=nom>"Télécharger l'état (CSV)"</a></p>
                    }.into_any()
                }
            }}
        </section>
    }
}

// ═══════════════════════════════════ Une version ═══════════════════════════════════

/// `/web/comptabilite/grilles/:id`.
#[component]
pub fn PageGrille() -> impl IntoView {
    let moteur = use_droits_moteur();
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    let version = RwSignal::new(0u32);
    // La grille publiée se montre après le rechargement du détail (le succès d'une écriture le recharge et recrée
    // `DetailGrille`) : le signal vit donc ici, au-dessus du détail, sinon le tableau publié disparaît aussitôt.
    let publication = RwSignal::new(None::<PublicationGrilleDto>);
    let detail = LocalResource::new(move || {
        let _ = version.get();
        let i = id();
        async move {
            match i {
                Some(i) => session::client().grille_detail(i).await.map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <Title text="Grille tarifaire"/>
        <p><a href=ADRESSE>"← Toutes les grilles"</a></p>
        {move || if !moteur.get().peut_lire_facturation() {
            view! {
                <AccesRefuse message="Les grilles tarifaires sont réservées à la comptabilité et à la direction."/>
            }.into_any()
        } else {
            match detail.get() {
                None => view! { <Squelette lignes=5 libelle="Chargement de la grille…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/>
                }.into_any(),
                Some(Ok(None)) => view! {
                    <EtatVide titre="Grille introuvable" message="L'adresse ne désigne aucune version."/>
                }.into_any(),
                Some(Ok(Some(d))) => view! { <DetailGrille detail=d version=version publication=publication/> }.into_any(),
            }
        }}
    }
}

#[component]
fn DetailGrille(
    detail: GrilleDetailDto,
    version: RwSignal<u32>,
    publication: RwSignal<Option<PublicationGrilleDto>>,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let v = detail.version.clone();
    let a = actions_possibles(&v.statut);
    let id = v.id;
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|n| *n += 1)));
    let gerer = move || moteur.get().peut_gerer_facturation();
    let tarifs = detail.tarifs.clone();
    let tranches = detail.tranches.clone();
    let choix = LocalResource::new(|| async { session::client().fauto_choix_tarifs().await });
    let effectifs =
        LocalResource::new(
            move || async move { session::client().fauto_effectifs_tarifs(id).await },
        );
    view! {
        <EnTetePage
            surtitre="Grille tarifaire".to_string()
            titre=titre_version(&v)
            sous_titre=format!("{} — {} tarif(s), {} tranche(s)", libelle_statut(&v.statut), v.nb_tarifs, v.nb_tranches)
        />
        <RetourEcriture ecriture=ecriture/>
        {v.vote_le.map(|d| view! {
            <p>{format!("Votée le {}{}", d.format("%d/%m/%Y"),
                v.vote_reference.as_deref().map(|r| format!(" ({r})")).unwrap_or_default())}</p>
        })}
        {v.motif.clone().map(|m| view! { <p>{format!("Motif : {m}")}</p> })}
        {v.effet_retroactif.then(|| view! {
            <Alerte niveau=Niveau::Info
                titre="Effet rétroactif proposé : les compléments ou avoirs sont à décider séparément, rien n'est appliqué automatiquement.".to_string()/>
        })}
        <TableTarifs tarifs=tarifs modifiable=a.modifier_tarifs id=id ecriture=ecriture choix=choix effectifs=effectifs/>
        {move || (gerer() && a.modifier_tarifs).then(|| view! {
            <FormulaireTarif id=id ecriture=ecriture choix=choix tranches=tranches.clone()/>
        })}
        {
            let tarifs = detail.tarifs.clone();
            move || (gerer() && a.modifier_tarifs && !tarifs.is_empty()).then(|| view! {
                <hausse::AugmenterTarifs id=id tarifs=tarifs.clone() ecriture=ecriture/>
            })
        }
        {
            let tranches = detail.tranches.clone();
            move || (gerer() && a.modifier_tarifs).then(|| view! {
                <tranches::SaisieTranches id=id tranches=tranches.clone() ecriture=ecriture/>
            })
        }
        <Controles id=id version=version/>
        {move || gerer().then(|| view! { <Cycle id=id actions=a ecriture=ecriture publication=publication/> })}
        {move || publication.get().map(|p| view! { <Publication p=p/> })}
    }
}

#[component]
fn TableTarifs(
    tarifs: Vec<TarifGrilleDto>,
    modifiable: bool,
    id: Uuid,
    ecriture: Ecriture,
    choix: LocalResource<Result<ChoixTarifsDto, ApiError>>,
    effectifs: LocalResource<Result<Vec<EffectifTarifDto>, ApiError>>,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    if tarifs.is_empty() {
        return view! {
            <EtatVide titre="Aucun tarif" message="Ajoutez les tarifs de chaque article de cette version."/>
        }
        .into_any();
    }
    let a_retirer = RwSignal::new(None::<Uuid>);
    let confirmer = RwSignal::new(false);
    let retirer = move |tarif: Uuid| {
        ecriture.lancer(async move {
            session::client().retirer_tarif_grille(id, tarif).await?;
            Ok("Tarif retiré.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="grille-tarifs-titre">
            <h2 id="grille-tarifs-titre">"Tarifs"</h2>
            {tarifs_par_article(&tarifs).into_iter().map(|(article, lignes)| view! {
                <table class="fin-tableau">
                    <caption>{article}</caption>
                    <thead><tr>
                        <th scope="col">"Concerne"</th>
                        <th scope="col">"Montant annuel"</th>
                        <th scope="col">"Élèves concernés"</th>
                        <th scope="col"><span class="visuellement-cache">"Actions"</span></th>
                    </tr></thead>
                    <tbody>
                        {lignes.into_iter().map(|t| {
                            let tid = t.id;
                            let tarif = t.clone();
                            view! {
                                <tr>
                                    <th scope="row">
                                        {move || portee_avec_noms(&tarif, choix.get().and_then(Result::ok).as_ref())}
                                        {t.tarif_par_defaut.then(|| view! { <Badge libelle="Par défaut" ton=TonEtat::Info/> })}
                                    </th>
                                    <td>{euros(t.montant_annuel_centimes)}</td>
                                    <td>{move || effectifs.get().and_then(Result::ok).and_then(|l| {
                                        l.iter().find(|e| e.tarif_id == tid).map(|e| match e.eleves {
                                            0 => view! { <Badge libelle="Aucun élève" ton=TonEtat::Avertissement/> }.into_any(),
                                            n => n.to_string().into_any(),
                                        })
                                    })}</td>
                                    <td>
                                        {move || (modifiable && moteur.get().peut_gerer_facturation()).then(|| view! {
                                            <Bouton variante=Variante::Secondaire
                                                desactive=Signal::derive(move || ecriture.en_cours.get())
                                                on_click=Callback::new(move |_| {
                                                    a_retirer.set(Some(tid));
                                                    confirmer.set(true);
                                                })>
                                                "Retirer"
                                            </Bouton>
                                        })}
                                    </td>
                                </tr>
                            }
                        }).collect_view()}
                    </tbody>
                </table>
            }).collect_view()}
            <Confirmation ouvert=confirmer id="grille-retirer-tarif" titre="Retirer ce tarif ?"
                message="Les élèves qu'il concernait n'auront plus de montant pour cet article."
                libelle_confirmer="Retirer"
                on_confirmer=Callback::new(move |_| if let Some(t) = a_retirer.get_untracked() { retirer(t) })/>
        </section>
    }
    .into_any()
}

#[component]
fn FormulaireTarif(
    id: Uuid,
    ecriture: Ecriture,
    choix: LocalResource<Result<ChoixTarifsDto, ApiError>>,
    tranches: Vec<TrancheQfDto>,
) -> impl IntoView {
    let articles = LocalResource::new(|| async { session::client().catalogue_articles().await });
    view! {
        <section class="classe-section" aria-labelledby="grille-tarif-ajout">
            <h2 id="grille-tarif-ajout">"Ajouter un tarif"</h2>
            {move || match (articles.get(), choix.get()) {
                (Some(Err(e)), _) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| articles.refetch())/>
                }.into_any(),
                (_, Some(Err(e))) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| choix.refetch())/>
                }.into_any(),
                (Some(Ok(a)), Some(Ok(c))) if !a.is_empty() => view! {
                    <SaisieTarif id=id articles=a choix=c tranches=tranches.clone() ecriture=ecriture/>
                }.into_any(),
                (Some(Ok(_)), Some(Ok(_))) => view! {
                    <p class="texte-attenue">"Le catalogue ne contient aucun article actif."</p>
                }.into_any(),
                _ => view! { <Squelette lignes=2 libelle="Chargement du catalogue…"/> }.into_any(),
            }}
        </section>
    }
}

/// Liste « tous » suivie des choix de l'établissement.
fn options_avec_tous(
    tous: &str,
    choix: impl IntoIterator<Item = (String, String)>,
) -> Vec<(String, String)> {
    std::iter::once((String::new(), tous.to_string()))
        .chain(choix)
        .collect()
}

#[component]
fn SaisieTarif(
    id: Uuid,
    articles: Vec<ArticleQualifieDto>,
    choix: ChoixTarifsDto,
    tranches: Vec<TrancheQfDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let options: Vec<(String, String)> = articles
        .iter()
        .filter(|a| a.actif)
        .map(|a| (a.id.to_string(), format!("{} — {}", a.code, a.libelle)))
        .collect();
    let paires = |l: &[ChoixDto]| {
        l.iter()
            .map(|x| (x.id.to_string(), x.libelle.clone()))
            .collect::<Vec<_>>()
    };
    let niveaux = options_avec_tous(
        "Tous les niveaux",
        choix.niveaux.iter().map(|n| (n.clone(), n.clone())),
    );
    let classes = options_avec_tous("Toutes les classes", paires(&choix.classes));
    let formations = options_avec_tous("Toutes les formations", paires(&choix.formations));
    let sites =
        (choix.sites.len() > 1).then(|| options_avec_tous("Tous les sites", paires(&choix.sites)));
    let regimes = options_avec_tous(
        "Tous les régimes",
        [
            ("externe", "Externe"),
            ("demi_pension", "Demi-pensionnaire"),
            ("interne", "Interne"),
        ]
        .map(|(v, l)| (v.to_string(), l.to_string())),
    );
    let statuts = options_avec_tous(
        "Scolaires et apprentis",
        [("scolaire", "Statut scolaire"), ("apprenti", "Apprentis")]
            .map(|(v, l)| (v.to_string(), l.to_string())),
    );
    let quotients = (!tranches.is_empty()).then(|| {
        options_avec_tous(
            "Tous les quotients",
            tranches.iter().map(|t| (t.code.clone(), t.libelle.clone())),
        )
    });
    let article = RwSignal::new(options.first().map(|o| o.0.clone()).unwrap_or_default());
    let niveau = RwSignal::new(String::new());
    let regime = RwSignal::new(String::new());
    let classe = RwSignal::new(String::new());
    let formation = RwSignal::new(String::new());
    let site = RwSignal::new(String::new());
    let statut = RwSignal::new(String::new());
    let tranche = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let defaut = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let ajouter = Callback::new(move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(art) = Uuid::parse_str(&article.get_untracked()) else {
            erreur.set(Some("Choisissez un article.".into()));
            return;
        };
        let m = match centimes_depuis_saisie(&montant.get_untracked()) {
            Ok(m) => m,
            Err(e) => {
                erreur.set(Some(e.into()));
                return;
            }
        };
        erreur.set(None);
        let code = tranche.get_untracked();
        let bornes = tranches.iter().find(|t| t.code == code);
        let t = NouveauTarif {
            article_id: art,
            niveau: optionnel(&niveau.get_untracked()),
            regime: optionnel(&regime.get_untracked()),
            classe_id: Uuid::parse_str(&classe.get_untracked()).ok(),
            mef_id: Uuid::parse_str(&formation.get_untracked()).ok(),
            site_id: Uuid::parse_str(&site.get_untracked()).ok(),
            statut_apprenant: optionnel(&statut.get_untracked()),
            qf_min_centimes: bornes.map(|b| b.qf_min_centimes),
            qf_max_centimes: bornes.and_then(|b| b.qf_max_centimes),
            montant_annuel_centimes: m,
            tarif_par_defaut: defaut.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().ajouter_tarif_grille(id, &t).await?;
            montant.set(String::new());
            Ok("Tarif ajouté.".to_string())
        });
    });
    view! {
        <form on:submit=move |ev| ajouter.run(ev) novalidate=true>
            <Selection id="tarif-article" libelle="Article" valeur=article options=options requis=true/>
            <Selection id="tarif-niveau" libelle="Niveau" valeur=niveau options=niveaux/>
            <Selection id="tarif-regime" libelle="Régime" valeur=regime options=regimes/>
            <Selection id="tarif-classe" libelle="Classe" valeur=classe options=classes/>
            <Selection id="tarif-formation" libelle="Formation" valeur=formation options=formations/>
            {sites.map(|s| view! { <Selection id="tarif-site" libelle="Site" valeur=site options=s/> })}
            <Selection id="tarif-statut" libelle="Statut de l'élève" valeur=statut options=statuts/>
            {quotients.map(|q| view! { <Selection id="tarif-quotient" libelle="Tranche de quotient" valeur=tranche options=q/> })}
            <ChampTexte id="tarif-montant" libelle="Montant annuel (€)" valeur=montant requis=true
                inputmode="decimal" erreur=Signal::derive(move || erreur.get())/>
            <Case id="tarif-defaut" libelle="Tarif par défaut pour cet article" coche=defaut/>
            <Bouton soumettre=true variante=Variante::Primaire
                en_cours=Signal::derive(move || ecriture.en_cours.get())>
                "Ajouter le tarif"
            </Bouton>
        </form>
    }
}

#[component]
fn Controles(id: Uuid, version: RwSignal<u32>) -> impl IntoView {
    let controles = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().grille_controles(id).await }
    });
    view! {
        <section class="classe-section" aria-labelledby="grille-controles-titre">
            <h2 id="grille-controles-titre">"Contrôles avant proposition"</h2>
            {move || match controles.get() {
                None => view! { <Squelette lignes=2 libelle="Contrôle de la grille…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| controles.refetch())/>
                }.into_any(),
                Some(Ok(c)) => vue_controles(c).into_any(),
            }}
        </section>
    }
}

fn vue_controles(c: ControlesGrilleDto) -> impl IntoView {
    if c.anomalies.is_empty() {
        return view! { <Alerte niveau=Niveau::Succes titre="Aucune anomalie : la grille peut être proposée.".to_string()/> }
            .into_any();
    }
    view! {
        {if c.proposable {
            view! { <Alerte niveau=Niveau::Info titre="Seulement des avertissements : la grille peut être proposée.".to_string()/> }.into_any()
        } else {
            view! { <Alerte niveau=Niveau::Avertissement titre="Des anomalies bloquantes empêchent la proposition.".to_string()/> }.into_any()
        }}
        <ul class="ui-liste">
            {c.anomalies.into_iter().map(|a| view! {
                <li class="ui-liste__element">
                    <div class="ui-liste__principal">
                        <span class="ui-liste__titre">{a.message}</span>
                        <span class="ui-liste__detail">
                            <Badge libelle={if a.bloquante { "Bloquante" } else { "Avertissement" }}
                                ton={if a.bloquante { TonEtat::Mal } else { TonEtat::Avertissement }}/>
                        </span>
                    </div>
                </li>
            }).collect_view()}
        </ul>
    }
    .into_any()
}

#[component]
fn Cycle(
    id: Uuid,
    actions: modele::Actions,
    ecriture: Ecriture,
    publication: RwSignal<Option<PublicationGrilleDto>>,
) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let date_vote = RwSignal::new(String::new());
    let date_vigueur = RwSignal::new(String::new());
    let retro = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let en_cours = Signal::derive(move || ecriture.en_cours.get());

    let proposer = Callback::new(move |_| {
        erreur.set(None);
        ecriture.lancer(async move {
            session::client().proposer_grille(id).await?;
            Ok("Grille proposée au vote.".to_string())
        });
    });
    let avec_motif = move |action: &'static str| {
        Callback::new(
            move |_| match texte_obligatoire(&motif.get_untracked(), "Motif") {
                Err(e) => erreur.set(Some(e)),
                Ok(m) => {
                    erreur.set(None);
                    ecriture.lancer(async move {
                        let c = session::client();
                        match action {
                            "retour" => {
                                c.retour_brouillon_grille(id, &m).await?;
                                Ok("Grille remise en brouillon.".to_string())
                            }
                            "abandon" => {
                                c.abandonner_grille(id, &m).await?;
                                Ok("Grille abandonnée.".to_string())
                            }
                            _ => {
                                let r = retro.get_untracked();
                                c.corriger_grille(id, &m, r).await?;
                                Ok("Correction enregistrée.".to_string())
                            }
                        }
                    });
                }
            },
        )
    };
    let voter = Callback::new(move |_| {
        let d = match lire_date(&date_vote.get_untracked()) {
            Ok(d) => d,
            Err(e) => return erreur.set(Some(e.into())),
        };
        let r = match texte_obligatoire(&reference.get_untracked(), "Référence de la délibération")
        {
            Ok(r) => r,
            Err(e) => return erreur.set(Some(e)),
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client().voter_grille(id, d, &r).await?;
            Ok("Vote enregistré.".to_string())
        });
    });
    let mettre_en_vigueur = Callback::new(move |_| {
        let d: NaiveDate = match lire_date(&date_vigueur.get_untracked()) {
            Ok(d) => d,
            Err(e) => return erreur.set(Some(e.into())),
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client().mise_en_vigueur_grille(id, d).await?;
            Ok("Grille mise en vigueur.".to_string())
        });
    });
    let publier = Callback::new(move |_| {
        ecriture.lancer(async move {
            let p = session::client().publier_grille(id).await?;
            publication.set(Some(p));
            Ok("Grille publiée.".to_string())
        });
    });
    let retour = avec_motif("retour");
    let abandon = avec_motif("abandon");
    let correction = avec_motif("correction");

    view! {
        <section class="classe-section" aria-labelledby="grille-cycle-titre">
            <h2 id="grille-cycle-titre">"Cycle de vie"</h2>
            {move || erreur.get().map(|e| view! { <Alerte niveau=Niveau::Erreur titre=e/> })}
            {actions.proposer.then(|| view! {
                <Bouton variante=Variante::Primaire desactive=en_cours on_click=proposer>
                    "Proposer au vote"
                </Bouton>
            })}
            {actions.voter.then(|| view! {
                <div>
                    <h3>"Enregistrer le vote"</h3>
                    <ChampTexte id="vote-date" libelle="Date de la délibération" valeur=date_vote genre="date" requis=true/>
                    <ChampTexte id="vote-ref" libelle="Référence de la délibération" valeur=reference requis=true/>
                    <Bouton variante=Variante::Primaire desactive=en_cours on_click=voter>"Enregistrer le vote"</Bouton>
                </div>
            })}
            {actions.mettre_en_vigueur.then(|| view! {
                <div>
                    <h3>"Mettre en vigueur"</h3>
                    <ChampTexte id="vigueur-date" libelle="En vigueur à partir du" valeur=date_vigueur genre="date" requis=true/>
                    <Bouton variante=Variante::Primaire desactive=en_cours on_click=mettre_en_vigueur>"Mettre en vigueur"</Bouton>
                </div>
            })}
            {(actions.retour_brouillon || actions.abandonner || actions.corriger).then(|| view! {
                <div>
                    <h3>"Motif"</h3>
                    <ChampTexte id="cycle-motif" libelle="Motif (obligatoire pour ces actions)" valeur=motif/>
                    {actions.corriger.then(|| view! {
                        <Case id="cycle-retro" libelle="Proposer un effet rétroactif (rien n'est appliqué automatiquement)" coche=retro/>
                        <Bouton variante=Variante::Secondaire desactive=en_cours on_click=correction>"Corriger la grille"</Bouton>
                    })}
                    {actions.retour_brouillon.then(|| view! {
                        <Bouton variante=Variante::Secondaire desactive=en_cours on_click=retour>"Remettre en brouillon"</Bouton>
                    })}
                    {actions.abandonner.then(|| view! {
                        <Bouton variante=Variante::Secondaire desactive=en_cours on_click=abandon>"Abandonner la version"</Bouton>
                    })}
                </div>
            })}
            {actions.publier.then(|| view! {
                <Bouton variante=Variante::Secondaire desactive=en_cours on_click=publier>"Publier la grille"</Bouton>
            })}
            <p><LienBouton href=ADRESSE variante=Variante::Secondaire>"Retour aux versions"</LienBouton></p>
        </section>
    }
}

#[component]
fn Publication(p: PublicationGrilleDto) -> impl IntoView {
    view! {
        <section class="classe-section" aria-labelledby="grille-pub-titre">
            <h2 id="grille-pub-titre">"Grille publiée"</h2>
            <p>{format!("{} · version {} — {}", p.annee_scolaire, p.numero, p.libelle)}</p>
            <table class="fin-tableau"><caption class="ui-sr">"Grille publiée"</caption>
                <thead><tr>
                    <th scope="col">"Article"</th>
                    <th scope="col">"Concerne"</th>
                    <th scope="col">"Montant annuel"</th>
                </tr></thead>
                <tbody>
                    {p.lignes.iter().map(|l| view! {
                        <tr>
                            <th scope="row">{l.article_libelle.clone()}</th>
                            <td>{[l.niveau.clone(), l.regime.clone(), l.tranche.clone()]
                                .into_iter().flatten().collect::<Vec<_>>().join(", ")}</td>
                            <td>{euros(l.montant_annuel_centimes)}</td>
                        </tr>
                    }).collect_view()}
                </tbody>
            </table>
        </section>
    }
}
