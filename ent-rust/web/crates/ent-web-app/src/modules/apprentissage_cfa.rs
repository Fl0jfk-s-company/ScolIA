//! `/web/apprentissage/cfa` : échanges avec le CFA, indicateurs et avis d'aptitude (socle 51, lots PBA8, PBA10 et PBA13). Le
//! serveur juge les droits (`interop.cfa`, `apprentissage.*`) et les règles ; l'écran déclare, exporte et affiche. Un export est figé
//! par le serveur (empreinte) ; un avis d'aptitude n'est qu'une date, jamais un contenu médical.

use ent_web_api::{ApiError, EchangeCfa, IndicateursCalcules};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::apprentissage_suivi::date_saisie;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

pub const ADRESSE_APPRENTISSAGE_CFA: &str = "/web/apprentissage/cfa";

/// Champs transmis selon le contenu choisi pour l'échange.
pub fn champs_du_contenu(contenu: &str) -> Vec<String> {
    let v: &[&str] = match contenu {
        "evaluations" => &["moyennes_matieres"],
        "contrats" => &["etat_contrat", "dates_contrat"],
        _ => &["jours_centre_attendus", "jours_absents"],
    };
    v.iter().map(|s| (*s).to_string()).collect()
}

pub fn libelle_frequence(f: &str) -> &'static str {
    match f {
        "mensuelle" => "mensuelle",
        "semestrielle" => "semestrielle",
        _ => "à la demande",
    }
}

/// Taux de présence en centre, en pourcentage lisible.
pub fn texte_taux(taux: Option<f64>) -> String {
    taux.map_or_else(
        || "non calculable".to_string(),
        |t| format!("{:.1} %", t * 100.0),
    )
}

pub fn uuid_saisi(texte: &str) -> Result<Uuid, String> {
    Uuid::parse_str(texte.trim())
        .map_err(|_| "Identifiant attendu (copié depuis la fiche concernée).".to_string())
}

#[component]
pub fn PageApprentissageCfa() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Échanges avec le CFA"/>
        <EnTetePage
            surtitre="Post-bac".to_string()
            titre="CFA, indicateurs et aptitudes".to_string()
            sous_titre="Échanges figés avec le CFA, indicateurs officiels et avis d'aptitude des mineurs.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Echanges/><Indicateurs/><Aptitude/> }.into_any(),
        }}
    }
}

#[component]
fn Echanges() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().apprentissage_echanges_cfa().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="cfa-ech">
            <h2 id="cfa-ech" class="vs-section-titre">"Échanges avec le CFA"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès aux échanges avec le CFA."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    {if l.is_empty() {
                        view! { <EtatVide titre="Aucun échange" message="Déclarez d'abord ce que vous échangez avec le CFA."/> }.into_any()
                    } else {
                        l.into_iter().map(|e| view! { <UnEchange echange=e ecriture=ecr/> }).collect_view().into_any()
                    }}
                    <FormEchange ecriture=ecr/>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormEchange(ecriture: Ecriture) -> impl IntoView {
    let cfa = RwSignal::new(String::new());
    let adaptateur = RwSignal::new("csv".to_string());
    let frequence = RwSignal::new("mensuelle".to_string());
    let contenu = RwSignal::new("assiduite".to_string());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (c, a, f) = (
            cfa.get_untracked(),
            adaptateur.get_untracked(),
            frequence.get_untracked(),
        );
        if c.trim().is_empty() || a.trim().is_empty() {
            return erreur.set(Some("Le CFA et le format sont obligatoires.".to_string()));
        }
        erreur.set(None);
        let champs = champs_du_contenu(&contenu.get_untracked());
        ecriture.lancer(async move {
            session::client()
                .apprentissage_declarer_echange(c.trim(), a.trim(), &f, &champs)
                .await?;
            Ok("Échange déclaré.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Déclarer un échange"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="cfa-n" libelle="CFA ou UFA partenaire" valeur=cfa requis=true/>
                <ChampTexte id="cfa-a" libelle="Format du fichier" valeur=adaptateur aide="Par exemple csv." requis=true/>
                <Selection id="cfa-f" libelle="Fréquence" valeur=frequence options=vec![
                    ("mensuelle".to_string(), "Mensuelle".to_string()),
                    ("semestrielle".to_string(), "Semestrielle".to_string()),
                    ("a_la_demande".to_string(), "À la demande".to_string()),
                ]/>
                <Selection id="cfa-c" libelle="Contenu" valeur=contenu options=vec![
                    ("assiduite".to_string(), "Assiduité en centre".to_string()),
                    ("evaluations".to_string(), "Évaluations du semestre".to_string()),
                    ("contrats".to_string(), "États et dates des contrats".to_string()),
                ]/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Déclarer"</Bouton></div>
            </form>
        </details>
    }
}

#[component]
fn UnEchange(echange: EchangeCfa, ecriture: Ecriture) -> impl IntoView {
    let id = echange.id;
    let jour = RwSignal::new(aujourdhui().to_string());
    let fin = RwSignal::new(aujourdhui().to_string());
    let erreur = RwSignal::new(None::<String>);
    let assiduite = move |_| {
        let d = match date_saisie(&jour.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        ecriture.lancer(async move {
            let e = session::client()
                .apprentissage_exporter_assiduite(id, d)
                .await?;
            Ok(format!(
                "Export figé : {} ligne(s), empreinte {}.",
                e.lignes.len(),
                &e.empreinte[..12]
            ))
        });
    };
    let evaluations = move |_| {
        let (du, au) = match (
            date_saisie(&jour.get_untracked()),
            date_saisie(&fin.get_untracked()),
        ) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(m), _) | (_, Err(m)) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        ecriture.lancer(async move {
            let e = session::client()
                .apprentissage_exporter_evaluations(id, du, au)
                .await?;
            Ok(format!(
                "Export figé : {} ligne(s), empreinte {}.",
                e.lignes.len(),
                &e.empreinte[..12]
            ))
        });
    };
    view! {
        <article class="pile carte">
            <h3>
                {echange.cfa_libelle}" "
                <Badge libelle=format!("{} · {}", echange.adaptateur_code, libelle_frequence(&echange.frequence)) ton=if echange.actif { TonEtat::Ok } else { TonEtat::Neutre }/>
            </h3>
            <ChampTexte id=format!("cfa-d-{id}") libelle="Du (ou jour du mois)" valeur=jour aide="AAAA-MM-JJ"/>
            <ChampTexte id=format!("cfa-e-{id}") libelle="Au (évaluations)" valeur=fin aide="AAAA-MM-JJ"/>
            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(assiduite)>"Exporter l'assiduité du mois"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(evaluations)>"Exporter les évaluations"</Bouton>
            </div>
        </article>
    }
}

#[component]
fn Indicateurs() -> impl IntoView {
    let calcules = LocalResource::new(|| async {
        session::client()
            .apprentissage_indicateurs(aujourdhui())
            .await
    });
    let publies = LocalResource::new(|| async {
        session::client().apprentissage_indicateurs_publies().await
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| publies.refetch()));
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="cfa-ind">
            <h2 id="cfa-ind" class="vs-section-titre">"Indicateurs"</h2>
            {move || match calcules.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès aux indicateurs."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| calcules.refetch())/> }.into_any(),
                Some(Ok(i)) => vue_calcules(i).into_any(),
            }}
            <h3>"Indicateurs officiels publiés"</h3>
            <p>"Ces valeurs sont reprises telles que publiées par la source officielle ; ScolIA ne les recalcule pas."</p>
            {move || match publies.get() {
                None => ().into_any(),
                Some(Err(_)) => ().into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun indicateur publié" message="Aucune valeur officielle n'est enregistrée."/> }.into_any(),
                Some(Ok(l)) => view! { <ul>{l.into_iter().map(|p| view! {
                    <li>{p.libelle}" : "{p.valeur}" "{p.unite}" ("{p.millesime}", relevé le "{p.releve_le.to_string()}")"</li>
                }).collect_view()}</ul> }.into_any(),
            }}
            <FormPublie ecriture=ecr/>
        </section>
    }
}

fn vue_calcules(i: IndicateursCalcules) -> impl IntoView {
    view! {
        <ul>
            <li>"Contrats en cours : "{i.contrats_en_cours}</li>
            <li>"Ruptures sur la période : "{i.ruptures_sur_la_periode}</li>
            <li>"Présence en centre : "{texte_taux(i.taux_presence_centre)}" ("{i.jours_absents}" jour(s) d'absence sur "{i.jours_centre_attendus}")"</li>
            {i.effectifs_par_statut.into_iter().map(|s| view! { <li>{s.statut}" : "{s.effectif}</li> }).collect_view()}
        </ul>
    }
}

#[component]
fn FormPublie(ecriture: Ecriture) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let valeur = RwSignal::new(String::new());
    let unite = RwSignal::new("%".to_string());
    let millesime = RwSignal::new(String::new());
    let source = RwSignal::new(String::new());
    let releve = RwSignal::new(aujourdhui().to_string());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let d = match date_saisie(&releve.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        let (c, l, v, u, m, s) = (
            code.get_untracked(),
            libelle.get_untracked(),
            valeur.get_untracked(),
            unite.get_untracked(),
            millesime.get_untracked(),
            source.get_untracked(),
        );
        if [&c, &l, &v, &u, &m, &s].iter().any(|t| t.trim().is_empty()) {
            return erreur.set(Some("Tous les champs sont obligatoires.".to_string()));
        }
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .apprentissage_publier_indicateur(
                    c.trim(),
                    l.trim(),
                    v.trim(),
                    u.trim(),
                    m.trim(),
                    s.trim(),
                    d,
                )
                .await?;
            Ok("Indicateur enregistré (ajout seul : une correction s'ajoute).".to_string())
        });
    };
    view! {
        <details>
            <summary>"Enregistrer un indicateur officiel"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="ind-c" libelle="Code" valeur=code requis=true/>
                <ChampTexte id="ind-l" libelle="Libellé" valeur=libelle requis=true/>
                <ChampTexte id="ind-v" libelle="Valeur" valeur=valeur inputmode="decimal" requis=true/>
                <ChampTexte id="ind-u" libelle="Unité" valeur=unite requis=true/>
                <ChampTexte id="ind-m" libelle="Millésime" valeur=millesime aide="Par exemple 2025." requis=true/>
                <ChampTexte id="ind-s" libelle="Adresse de la source" valeur=source aide="https://…" requis=true/>
                <ChampTexte id="ind-r" libelle="Relevé le" valeur=releve aide="AAAA-MM-JJ" requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton></div>
            </form>
        </details>
    }
}

#[component]
fn Aptitude() -> impl IntoView {
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let eleve = RwSignal::new(String::new());
    let derogation = RwSignal::new(String::new());
    let avis = RwSignal::new(aujourdhui().to_string());
    let jusqu = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (e, dg) = match (
            uuid_saisi(&eleve.get_untracked()),
            uuid_saisi(&derogation.get_untracked()),
        ) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(m), _) | (_, Err(m)) => return erreur.set(Some(m)),
        };
        let (a, j) = match (
            date_saisie(&avis.get_untracked()),
            date_saisie(&jusqu.get_untracked()),
        ) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(m), _) | (_, Err(m)) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        ecr.lancer(async move {
            session::client()
                .apprentissage_enregistrer_aptitude(e, dg, a, j)
                .await?;
            Ok("Avis d'aptitude enregistré (dates seulement, aucun contenu médical).".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="cfa-apt">
            <h2 id="cfa-apt" class="vs-section-titre">"Avis d'aptitude d'un mineur"</h2>
            <p>"Seules les dates de l'avis sont conservées. Aucun diagnostic ni information médicale n'est demandé."</p>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="apt-e" libelle="Identifiant du jeune" valeur=eleve requis=true/>
                <ChampTexte id="apt-d" libelle="Identifiant de la dérogation" valeur=derogation requis=true/>
                <ChampTexte id="apt-a" libelle="Avis rendu le" valeur=avis aide="AAAA-MM-JJ" requis=true/>
                <ChampTexte id="apt-j" libelle="Valable jusqu'au" valeur=jusqu aide="AAAA-MM-JJ" requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecr.en_cours>"Enregistrer l'avis"</Bouton></div>
            </form>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contenus_champs_et_textes() {
        assert_eq!(champs_du_contenu("evaluations"), vec!["moyennes_matieres"]);
        assert_eq!(champs_du_contenu("assiduite").len(), 2);
        assert_eq!(libelle_frequence("a_la_demande"), "à la demande");
        assert_eq!(texte_taux(Some(0.9)), "90.0 %");
        assert_eq!(texte_taux(None), "non calculable");
        assert!(uuid_saisi("pas un uuid").is_err());
        assert!(uuid_saisi("00000000-0000-4000-8000-000000000001").is_ok());
    }
}
