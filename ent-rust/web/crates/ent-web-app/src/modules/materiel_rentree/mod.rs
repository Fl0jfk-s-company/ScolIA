//! Préparation de rentrée (socle 44, lot RM8) : besoins comparés au stock, quantités à commander, tâches. L'écran n'ajoute
//! aucune règle : effectifs, stock et droits viennent du serveur.

use ent_web_ui::{Bouton, ChampTexte, EnTetePage, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use ent_types::materiel_rentree::*;

const CATEGORIES: [(&str, &str); 8] = [
    ("informatique", "Informatique"),
    ("audiovisuel", "Audiovisuel"),
    ("manuel", "Manuels"),
    ("cle", "Clés"),
    ("sport", "Sport"),
    ("laboratoire", "Laboratoire"),
    ("mobilier", "Mobilier"),
    ("autre", "Autre"),
];
const BASES: [(&str, &str); 3] = [
    ("eleve", "Par élève"),
    ("classe", "Par classe"),
    ("fixe", "Quantité fixe"),
];

fn options(t: &[(&str, &str)]) -> Vec<(String, String)> {
    t.iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

fn entier(s: &str) -> Option<i32> {
    s.trim().parse().ok()
}

fn ligne_besoin(b: &RentreeBesoinDto) -> String {
    let effectif = match b.effectif_source.as_str() {
        "fixe" => String::new(),
        "saisi" => format!(" · effectif saisi {}", b.effectif),
        "annee" => format!(" · effectif {}", b.effectif),
        "annee_courante" => format!(" · effectif {} (année en cours)", b.effectif),
        _ => " · effectif inconnu, à saisir".to_string(),
    };
    format!(
        "{}{}{} · besoin {} · stock {} · à commander {}",
        b.libelle,
        b.niveau
            .as_ref()
            .map(|n| format!(" ({n})"))
            .unwrap_or_default(),
        effectif,
        b.total,
        b.stock,
        b.a_commander
    )
}

#[component]
pub fn PageRentree() -> impl IntoView {
    let annee = RwSignal::new(String::new());
    let tableau = LocalResource::new(move || {
        let a = Uuid::parse_str(&annee.get()).ok();
        async move { session::client().rentree_tableau(a).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| tableau.refetch()));
    view! {
        <Title text="Préparation de rentrée"/>
        <EnTetePage
            surtitre="Matériel".to_string()
            titre="Préparation de rentrée".to_string()
            sous_titre="Besoins, commandes à prévoir et tâches avant la rentrée.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match tableau.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de la rentrée…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
            Some(Ok(t)) => view! { <Contenu t=t annee=annee ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(t: RentreeTableauDto, annee: RwSignal<String>, ecriture: Ecriture) -> impl IntoView {
    let Some(an) = t.annee_id else {
        return view! { <p class="texte-attenue">"Aucune année scolaire n'est définie."</p> }
            .into_any();
    };
    let annees: Vec<(String, String)> = t
        .annees
        .iter()
        .map(|a| (a.id.to_string(), a.libelle.clone()))
        .collect();
    let choix = RwSignal::new(an.to_string());
    let s = |v: &str| RwSignal::new(v.to_string());
    let (nom, cat, niveau, base, qte, eff, stock) =
        (s(""), s("autre"), s(""), s("eleve"), s("1"), s(""), s(""));
    let (t_nom, t_date, t_qui) = (s(""), s(""), s(""));
    let (marge, rappel) = (
        s(&t.reglage.marge_pct.to_string()),
        s(&t.reglage.rappel_jours.to_string()),
    );
    let erreur = RwSignal::new(None::<String>);
    let niveaux: Vec<(String, String)> =
        std::iter::once((String::new(), "Tous les niveaux".to_string()))
            .chain(t.niveaux.iter().map(|n| (n.clone(), n.clone())))
            .collect();
    let personnes: Vec<(String, String)> =
        std::iter::once((String::new(), "Les gestionnaires".to_string()))
            .chain(
                t.personnes
                    .iter()
                    .map(|p| (p.user_id.to_string(), p.nom.clone())),
            )
            .collect();
    let a_commander: Vec<String> = t
        .besoins
        .iter()
        .filter(|b| b.a_commander > 0)
        .map(|b| format!("{} × {}", b.a_commander, b.libelle))
        .collect();
    view! {
        <div class="fiche-urgence__actions">
            <Selection id="rentree-annee" libelle="Année préparée" valeur=choix options=annees/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| annee.set(choix.get_untracked()))>"Afficher"</Bouton>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
        </div>
        <section aria-labelledby="rentree-commandes">
            <h2 id="rentree-commandes" class="vs-section-titre">"Commandes à prévoir"</h2>
            {if a_commander.is_empty() {
                view! { <p class="texte-attenue">"Rien à commander d'après les besoins saisis."</p> }.into_any()
            } else {
                view! { <ul class="voy-liste voy-liste--simple">{a_commander.into_iter().map(|l| view! { <li class="voy-ligne">{l}</li> }).collect_view()}</ul> }.into_any()
            }}
        </section>
        <section aria-labelledby="rentree-besoins">
            <h2 id="rentree-besoins" class="vs-section-titre">"Besoins"</h2>
            <ul class="voy-liste voy-liste--simple">
                {t.besoins.into_iter().map(|b| view! { <Besoin b=b ecriture=ecriture/> }).collect_view()}
            </ul>
            <details class="fiche-urgence__actions">
                <summary>"Ajouter un besoin"</summary>
                <ChampTexte id="rentree-b-nom" libelle="Désignation (la même que dans l'inventaire pour compter le stock)" valeur=nom/>
                <Selection id="rentree-b-cat" libelle="Catégorie" valeur=cat options=options(&CATEGORIES)/>
                <Selection id="rentree-b-niv" libelle="Niveau" valeur=niveau options=niveaux/>
                <Selection id="rentree-b-base" libelle="Calcul" valeur=base options=options(&BASES)/>
                <ChampTexte id="rentree-b-qte" libelle="Quantité" valeur=qte genre="number"/>
                <ChampTexte id="rentree-b-eff" libelle="Effectif prévu (vide : d'après les classes)" valeur=eff genre="number"/>
                <ChampTexte id="rentree-b-stock" libelle="Stock (vide : d'après l'inventaire)" valeur=stock genre="number"/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Some(quantite) = entier(&qte.get_untracked()) else {
                        erreur.set(Some("Indiquez la quantité.".into()));
                        return;
                    };
                    erreur.set(None);
                    let x = RentreeBesoinSaisieDto {
                        annee_id: an,
                        libelle: nom.get_untracked(),
                        categorie: cat.get_untracked(),
                        niveau: Some(niveau.get_untracked()).filter(|n| !n.is_empty()),
                        base: base.get_untracked(),
                        quantite,
                        effectif_prevu: entier(&eff.get_untracked()),
                        stock_saisi: entier(&stock.get_untracked()),
                    };
                    ecriture.lancer(async move {
                        session::client().rentree_besoin_creer(&x).await?;
                        Ok("Besoin ajouté.".to_string())
                    })
                })>"Ajouter"</Bouton>
            </details>
        </section>
        <section aria-labelledby="rentree-taches">
            <h2 id="rentree-taches" class="vs-section-titre">"Tâches de rentrée"</h2>
            <div class="fiche-urgence__actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().rentree_preparer(&RentreePreparerDto { annee_id: an }).await?;
                        Ok("Tâches types ajoutées.".to_string())
                    })
                })>"Ajouter les tâches types"</Bouton>
            </div>
            <ul class="voy-liste voy-liste--simple">
                {t.taches.into_iter().map(|x| view! { <Tache x=x ecriture=ecriture/> }).collect_view()}
            </ul>
            <details class="fiche-urgence__actions">
                <summary>"Ajouter une tâche"</summary>
                <ChampTexte id="rentree-t-nom" libelle="Tâche" valeur=t_nom/>
                <ChampTexte id="rentree-t-date" libelle="Échéance" valeur=t_date genre="date"/>
                <Selection id="rentree-t-qui" libelle="Responsable" valeur=t_qui options=personnes/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Ok(echeance) = chrono::NaiveDate::parse_from_str(t_date.get_untracked().trim(), "%Y-%m-%d") else {
                        erreur.set(Some("Indiquez l'échéance.".into()));
                        return;
                    };
                    erreur.set(None);
                    let x = RentreeTacheSaisieDto {
                        annee_id: an,
                        libelle: t_nom.get_untracked(),
                        echeance,
                        responsable_user_id: Uuid::parse_str(&t_qui.get_untracked()).ok(),
                    };
                    ecriture.lancer(async move {
                        session::client().rentree_tache_creer(&x).await?;
                        Ok("Tâche ajoutée.".to_string())
                    })
                })>"Ajouter"</Bouton>
            </details>
        </section>
        <details class="fiche-urgence__actions">
            <summary>"Réglages"</summary>
            <ChampTexte id="rentree-g-marge" libelle="Marge de réserve (%)" valeur=marge genre="number"/>
            <ChampTexte id="rentree-g-rappel" libelle="Rappeler les tâches avant (jours)" valeur=rappel genre="number"/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let (Some(marge_pct), Some(rappel_jours)) = (entier(&marge.get_untracked()), entier(&rappel.get_untracked())) else {
                    erreur.set(Some("Saisissez des nombres.".into()));
                    return;
                };
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().rentree_regler(&RentreeReglageDto { marge_pct, rappel_jours }).await?;
                    Ok("Réglages enregistrés.".to_string())
                })
            })>"Enregistrer"</Bouton>
        </details>
    }
    .into_any()
}

#[component]
fn Besoin(b: RentreeBesoinDto, ecriture: Ecriture) -> impl IntoView {
    let id = b.id;
    let version = b.version;
    let texte = ligne_besoin(&b);
    let qte = RwSignal::new(b.quantite.to_string());
    let eff = RwSignal::new(b.effectif_prevu.map(|x| x.to_string()).unwrap_or_default());
    let stock = RwSignal::new(b.stock_saisi.map(|x| x.to_string()).unwrap_or_default());
    let quantite_actuelle = b.quantite;
    let envoyer = move |actif: bool| {
        let x = RentreeBesoinModifDto {
            version,
            quantite: entier(&qte.get_untracked()).unwrap_or(quantite_actuelle),
            effectif_prevu: entier(&eff.get_untracked()),
            stock_saisi: entier(&stock.get_untracked()),
            actif,
        };
        ecriture.lancer(async move {
            session::client().rentree_besoin_modifier(id, &x).await?;
            Ok("Besoin mis à jour.".to_string())
        })
    };
    view! {
        <li class="voy-ligne">
            <span>{texte}</span>
            <details class="fiche-urgence__actions">
                <summary>"Modifier"</summary>
                <ChampTexte id=format!("rentree-q-{id}") libelle="Quantité" valeur=qte genre="number"/>
                <ChampTexte id=format!("rentree-e-{id}") libelle="Effectif prévu" valeur=eff genre="number"/>
                <ChampTexte id=format!("rentree-s-{id}") libelle="Stock" valeur=stock genre="number"/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| envoyer(true))>"Enregistrer"</Bouton>
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| envoyer(false))>"Retirer"</Bouton>
            </details>
        </li>
    }
}

#[component]
fn Tache(x: RentreeTacheDto, ecriture: Ecriture) -> impl IntoView {
    let id = x.id;
    let faite = x.fait_le.is_some();
    let etat = match x.etat.as_str() {
        "faite" => "faite",
        "retard" => "en retard",
        "proche" => "bientôt",
        _ => "à venir",
    };
    let texte = format!(
        "{} · {} · {}{}",
        x.echeance.format("%d/%m/%Y"),
        x.libelle,
        etat,
        x.responsable_nom
            .map(|n| format!(" · {n}"))
            .unwrap_or_default()
    );
    view! {
        <li class="voy-ligne">
            <span>{texte}</span>
            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().rentree_tache_fait(id, &RentreeFaitDto { fait: !faite }).await?;
                    Ok("Tâche mise à jour.".to_string())
                })
            })>{if faite { "Rouvrir" } else { "Fait" }}</Bouton>
        </li>
    }
}
