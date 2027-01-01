//! Page « Ce que ScolIA fait automatiquement ici » (socle 31, lot AU2) : `/web/automatismes`. Chaque automatisme
//! intégré avec son socle, son caractère (obligatoire, réglable), son état, son dernier passage et ses paramètres
//! bornés. Le serveur refuse de désactiver un automatisme obligatoire ; l'écran n'en propose pas le bouton.

mod controles;
mod regles;
pub use controles::PageControles;
pub use regles::PageRegles;

use ent_types::automatismes::AutomatismeDto;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

pub fn libelle_mode(mode: &str) -> &'static str {
    match mode {
        "obligatoire" => "Obligatoire",
        "reglable" => "Réglable",
        "desactivable" => "Désactivable",
        _ => "Autre",
    }
}

pub fn libelle_resultat(r: &str) -> &'static str {
    match r {
        "succes" => "réussi",
        "echec" => "en échec",
        "saute_verrou" => "laissé à une autre instance",
        "saute_gel" => "suspendu (gel)",
        "saute_restauration" => "suspendu (restauration)",
        _ => "inconnu",
    }
}

/// Le registre des automatismes en tableur (séparateur « ; »), pour le dossier de l'établissement ou du délégué à la
/// protection des données. Une cellule qui commencerait comme une formule est neutralisée.
pub fn registre_csv(liste: &[AutomatismeDto]) -> String {
    let cellule = |v: &str| {
        let v = if v.starts_with(['=', '+', '-', '@']) {
            format!("'{v}")
        } else {
            v.to_string()
        };
        format!("\"{}\"", v.replace('"', "\"\""))
    };
    let mut s = String::from(
        "\u{feff}Socle;Automatisme;Description;Caractère;État;Touche l'extérieur;Paramètres;Dernier passage;Échecs sur 30 jours\r\n",
    );
    for a in liste {
        let parametres = a
            .params
            .iter()
            .map(|p| format!("{} : {}", p.libelle, p.valeur))
            .collect::<Vec<_>>()
            .join(" ; ");
        let passage = a
            .dernier_passage
            .map(|d| d.format("%d/%m/%Y %H:%M").to_string())
            .unwrap_or_default();
        let ligne = [
            a.socle.to_string(),
            a.libelle.clone(),
            a.description.clone(),
            libelle_mode(&a.mode).to_string(),
            (if a.actif { "Actif" } else { "Désactivé" }).to_string(),
            (if a.externe { "Oui" } else { "Non" }).to_string(),
            parametres,
            passage,
            a.echecs_30j.to_string(),
        ];
        s.push_str(
            &ligne
                .iter()
                .map(|c| cellule(c))
                .collect::<Vec<_>>()
                .join(";"),
        );
        s.push_str("\r\n");
    }
    s
}

#[component]
pub fn PageAutomatismes() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Automatismes"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Ce que ScolIA fait automatiquement ici".to_string()
            sous_titre="Tout ce qui tourne seul, ce qui se règle, et son dernier passage.".to_string()
        />
        <p><a href="/web/automatismes/regles">"Les règles créées par l'établissement"</a></p>
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel || !moteur.get().a("automatismes.lire") => {
                view! { <AccesRefuse message="Cette page est réservée à l'administration et à la direction."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Corps regler=moteur.get().a("automatismes.regler")/> }.into_any(),
        }}
    }
}

#[component]
fn Corps(regler: bool) -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().automatismes().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des automatismes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun automatisme" message="Aucun automatisme n'est déclaré."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ExportRegistre liste=l.clone()/>
                <ul class="per-liste">
                    {l.into_iter().map(|a| view! { <Carte a=a regler=regler ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn ExportRegistre(liste: Vec<AutomatismeDto>) -> impl IntoView {
    let erreur = RwSignal::new(None::<String>);
    let liste = StoredValue::new(liste);
    view! {
        <p>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let csv = liste.with_value(|l| registre_csv(l));
                erreur.set(enregistrer_telechargement("registre-automatismes.csv", "text/csv;charset=utf-8", csv.as_bytes()).err());
            })>
                "Exporter le registre (tableur)"
            </Bouton>
        </p>
        {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
    }
}

/// `1050` → `17:30`.
fn heure_de_minutes(m: i32) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// `17:30` → `1050`.
fn minutes_de_heure(h: &str) -> Option<i32> {
    let t = crate::noyau::temps::lire_heure(h.trim())?;
    i32::try_from(chrono::Timelike::num_seconds_from_midnight(&t) / 60).ok()
}

#[component]
fn Carte(a: AutomatismeDto, regler: bool, ecriture: Ecriture) -> impl IntoView {
    let code = a.code.clone();
    let reglable = regler && a.mode != "obligatoire";
    let ton = if a.actif {
        TonEtat::Ok
    } else {
        TonEtat::Neutre
    };
    let passage = match (&a.dernier_passage, &a.dernier_resultat) {
        (Some(d), Some(r)) => Some(format!(
            "Dernier passage : {} ({})",
            d.format("%d/%m/%Y %H:%M"),
            libelle_resultat(r)
        )),
        _ => None,
    };
    let (c1, c2) = (code.clone(), code.clone());
    let actif = a.actif;
    let titre = a.libelle.clone();
    let params = a.params.clone();
    view! {
        <li class="per-carte">
            <div class="per-carte__tete">
                <strong>{a.libelle.clone()}</strong>
                <span class="texte-attenue">{format!("Socle {}", a.socle)}</span>
                <Badge libelle=libelle_mode(&a.mode).to_string() ton=TonEtat::Info/>
                <Badge libelle=(if a.actif { "Actif" } else { "Désactivé" }).to_string() ton=ton/>
                {a.externe.then(|| view! { <Badge libelle="Touche l'extérieur".to_string() ton=TonEtat::Avertissement/> })}
            </div>
            <p>{a.description.clone()}</p>
            {passage.map(|p| view! { <p class="texte-attenue">{p}</p> })}
            {(a.echecs_30j > 0).then(|| view! { <p class="per-refus">{format!("{} échec(s) sur 30 jours", a.echecs_30j)}</p> })}
            {params.into_iter().map(|p| {
                let c = c2.clone();
                // Un paramètre « heure_… » est une heure du jour, enregistrée en minutes depuis minuit.
                let est_heure = p.code.starts_with("heure_");
                let afficher = move |m: i32| if est_heure { heure_de_minutes(m) } else { m.to_string() };
                let valeur = RwSignal::new(afficher(p.valeur));
                let libelle = format!("{} ({}–{})", p.libelle, afficher(p.min), afficher(p.max));
                let (pc, pmin, pmax) = (p.code.clone(), p.min, p.max);
                view! {
                    <ChampTexte id=format!("auto-{c}-{pc}") libelle=libelle valeur=valeur genre={if est_heure { "time" } else { "number" }}/>
                    {reglable.then(|| {
                        let (c, pc) = (c.clone(), pc.clone());
                        view! {
                            <Bouton
                                variante=Variante::Secondaire
                                en_cours=ecriture.en_cours
                                on_click=Callback::new(move |_| {
                                    let (c, pc) = (c.clone(), pc.clone());
                                    let saisie = valeur.get_untracked();
                                    let lue = if est_heure { minutes_de_heure(&saisie) } else { saisie.trim().parse::<i32>().ok() };
                                    match lue {
                                        Some(v) if (pmin..=pmax).contains(&v) => ecriture.lancer(async move {
                                            session::client().automatismes_regler(&c, None, Some((&pc, v))).await?;
                                            Ok("Paramètre enregistré.".to_string())
                                        }),
                                        _ => ecriture.lancer(async move { Err(ent_web_api::ApiError::Invalide("Valeur hors des bornes.".into())) }),
                                    }
                                })
                            >
                                "Enregistrer le paramètre"
                            </Bouton>
                        }
                    })}
                }
            }).collect_view()}
            {reglable.then(|| view! {
                <div class="per-carte__actions">
                    <Bouton
                        variante=Variante::Discret
                        libelle_accessible=format!("{} : {}", if actif { "Désactiver" } else { "Activer" }, titre)
                        en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            let c = c1.clone();
                            ecriture.lancer(async move {
                                session::client().automatismes_regler(&c, Some(!actif), None).await?;
                                Ok(if actif { "Automatisme désactivé." } else { "Automatisme activé." }.to_string())
                            });
                        })
                    >
                        {if actif { "Désactiver" } else { "Activer" }}
                    </Bouton>
                </div>
            })}
        </li>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_heure_se_saisit_et_se_relit() {
        assert_eq!(heure_de_minutes(1050), "17:30");
        assert_eq!(minutes_de_heure("17:30"), Some(1050));
        assert_eq!(minutes_de_heure("tard"), None);
    }

    #[test]
    fn le_registre_en_tableur_neutralise_les_formules() {
        let ligne = AutomatismeDto {
            code: "x".into(),
            socle: 31,
            libelle: "=1+1".into(),
            description: "Dit \"bonjour\" ; puis rien".into(),
            externe: true,
            mode: "reglable".into(),
            actif: false,
            params: Vec::new(),
            dernier_passage: None,
            dernier_resultat: None,
            echecs_30j: 2,
        };
        let csv = registre_csv(&[ligne]);
        assert!(csv.starts_with('\u{feff}'));
        assert!(csv.contains(
            "\"31\";\"'=1+1\";\"Dit \"\"bonjour\"\" ; puis rien\";\"Réglable\";\"Désactivé\";\"Oui\";\"\";\"\";\"2\"\r\n"
        ));
    }
}
