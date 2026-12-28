//! **Listes de discipline de l'établissement** (`/web/discipline/catalogue`, `discipline.parametrer`) : punitions
//! proposées et catégories de faits. Les listes arrivent remplies ; on renomme, on décoche, on ajoute. Rien ne se
//! supprime : une ligne décochée n'est plus proposée, l'historique garde son libellé. Le serveur juge le droit,
//! refuse les intitulés de punition interdits et déduit les obligations légales du code d'une catégorie.

use ent_types::discipline_d2::TypePunitionDto;
use ent_web_api::discipline_types::CategorieFaitDto;
use ent_web_api::{ApiError, TypePunitionSaisie};
use ent_web_ui::{
    Bouton, Case, ChampTexte, EnTetePage, LienBouton, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Natures de punition que l'on peut ajouter ; l'exclusion de cours naît de l'appel mais se nomme aussi ici.
const NATURES: [(&str, &str); 7] = [
    ("inscription_carnet", "Inscription au carnet"),
    ("excuse", "Excuse orale ou écrite"),
    ("devoir_supplementaire", "Devoir supplémentaire"),
    ("retenue", "Retenue"),
    ("exclusion_cours", "Exclusion ponctuelle de cours"),
    ("travail_reparation", "Travail d'intérêt scolaire"),
    ("autre", "Autre punition"),
];

fn nature_libelle(code: &str) -> &'static str {
    NATURES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("Punition", |(_, l)| l)
}

/// Durée saisie en minutes ; vide : pas de durée par défaut.
fn duree(saisie: &str) -> Result<Option<i16>, &'static str> {
    match saisie.trim() {
        "" => Ok(None),
        t => t
            .parse()
            .map(Some)
            .map_err(|_| "La durée s'écrit en minutes (par exemple 60)."),
    }
}

/// Le rang suivant, pour qu'une ligne ajoutée se place en fin de liste.
fn rang_suivant(rangs: impl Iterator<Item = i16>) -> i16 {
    rangs.max().map_or(0, |m| m.saturating_add(10).min(999))
}

/// Codes ScolIA présents dans la liste, avec le premier libellé de chacun (celui d'origine).
fn codes(categories: &[CategorieFaitDto]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    for c in categories {
        if !v.iter().any(|(code, _)| *code == c.code_scolia) {
            v.push((c.code_scolia.clone(), c.libelle.clone()));
        }
    }
    v
}

#[component]
pub fn PageCatalogueDiscipline() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let listes = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let types = session::client().discipline_types_punition().await?;
            let categories = session::client().discipline_categories().await?;
            Ok::<_, ApiError>((types, categories))
        }
    });
    view! {
        <Title text="Punitions et faits"/>
        <EnTetePage titre="Punitions et faits".to_string()
            sous_titre="Les listes de votre établissement. Une ligne décochée n'est plus proposée.".to_string()>
            <LienBouton href="/web/discipline" variante=Variante::Secondaire>"Discipline"</LienBouton>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        {move || match listes.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement des listes…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| listes.refetch())/>
            }.into_any(),
            Some(Ok((types, categories))) => view! {
                <Punitions types=types ecriture=ecriture/>
                <Faits categories=categories ecriture=ecriture/>
            }.into_any(),
        }}
    }
}

fn enregistrer_type(ecriture: Ecriture, t: TypePunitionSaisie) {
    ecriture.lancer(async move {
        session::client()
            .discipline_enregistrer_type_punition(&t)
            .await?;
        Ok(format!("« {} » enregistrée.", t.libelle))
    });
}

#[component]
fn Punitions(types: Vec<TypePunitionDto>, ecriture: Ecriture) -> impl IntoView {
    let rang = rang_suivant(types.iter().map(|t| t.ordre));
    let libelle = RwSignal::new(String::new());
    let nature = RwSignal::new("retenue".to_string());
    let ajouter = Callback::new(move |_: ()| {
        enregistrer_type(
            ecriture,
            TypePunitionSaisie {
                id: None,
                nature: nature.get_untracked(),
                libelle: libelle.get_untracked(),
                duree_defaut_minutes: None,
                actif: true,
                ordre: rang,
            },
        );
    });
    view! {
        <section class="pile" aria-labelledby="cat-punitions">
            <h2 id="cat-punitions">"Punitions"</h2>
            {types.into_iter().map(|t| view! { <LignePunition t=t ecriture=ecriture/> }).collect_view()}
            <fieldset class="pile carte">
                <legend>"Ajouter une punition"</legend>
                <ChampTexte id="cat-p-nouveau" libelle="Intitulé" valeur=libelle/>
                <Selection id="cat-p-nature" libelle="Nature" valeur=nature
                    options=NATURES.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect()/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=ajouter>"Ajouter"</Bouton>
            </fieldset>
        </section>
    }
}

#[component]
fn LignePunition(t: TypePunitionDto, ecriture: Ecriture) -> impl IntoView {
    let TypePunitionDto {
        id,
        nature,
        libelle: initial,
        duree_defaut_minutes,
        actif: initial_actif,
        ordre,
    } = t;
    let libelle = RwSignal::new(initial.clone());
    let actif = RwSignal::new(initial_actif);
    let minutes = RwSignal::new(duree_defaut_minutes.map_or_else(String::new, |m| m.to_string()));
    let avec_duree = nature == "retenue";
    let legende = format!("{initial} ({})", nature_libelle(&nature));
    let nature = StoredValue::new(nature);
    let enregistrer = Callback::new(move |_: ()| match duree(&minutes.get_untracked()) {
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
        Ok(d) => enregistrer_type(
            ecriture,
            TypePunitionSaisie {
                id: Some(id),
                nature: nature.get_value(),
                libelle: libelle.get_untracked(),
                duree_defaut_minutes: d,
                actif: actif.get_untracked(),
                ordre,
            },
        ),
    });
    view! {
        <fieldset class="pile carte">
            <legend>{legende}</legend>
            <ChampTexte id=format!("cat-p-{id}") libelle="Intitulé" valeur=libelle/>
            {avec_duree.then(|| view! {
                <ChampTexte id=format!("cat-pd-{id}") libelle="Durée habituelle (minutes)" valeur=minutes inputmode="numeric"/>
            })}
            <Case id=format!("cat-pa-{id}") libelle="Proposée" coche=actif/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
        </fieldset>
    }
}

fn enregistrer_categorie(
    ecriture: Ecriture,
    id: Option<Uuid>,
    code: String,
    libelle: String,
    actif: bool,
    ordre: i16,
) {
    ecriture.lancer(async move {
        session::client()
            .discipline_enregistrer_categorie(id, &code, &libelle, actif, ordre)
            .await?;
        Ok(format!("« {libelle} » enregistrée."))
    });
}

#[component]
fn Faits(categories: Vec<CategorieFaitDto>, ecriture: Ecriture) -> impl IntoView {
    let rang = rang_suivant(categories.iter().map(|c| c.ordre));
    let familles = codes(&categories);
    let libelle = RwSignal::new(String::new());
    let code = RwSignal::new(familles.first().map(|f| f.0.clone()).unwrap_or_default());
    let ajouter = Callback::new(move |_: ()| {
        enregistrer_categorie(
            ecriture,
            None,
            code.get_untracked(),
            libelle.get_untracked(),
            true,
            rang,
        );
    });
    view! {
        <section class="pile" aria-labelledby="cat-faits">
            <h2 id="cat-faits">"Faits déclarés"</h2>
            {categories.into_iter().map(|c| view! { <LigneFait c=c ecriture=ecriture/> }).collect_view()}
            <fieldset class="pile carte">
                <legend>"Ajouter un fait"</legend>
                <ChampTexte id="cat-f-nouveau" libelle="Intitulé" valeur=libelle/>
                <Selection id="cat-f-code" libelle="De la même famille que" valeur=code options=familles
                    aide="La famille décide des obligations légales (violence, arme, harcèlement…)."/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=ajouter>"Ajouter"</Bouton>
            </fieldset>
        </section>
    }
}

#[component]
fn LigneFait(c: CategorieFaitDto, ecriture: Ecriture) -> impl IntoView {
    let libelle = RwSignal::new(c.libelle.clone());
    let actif = RwSignal::new(c.actif);
    let (id, ordre) = (c.id, c.ordre);
    let code = StoredValue::new(c.code_scolia);
    let enregistrer = Callback::new(move |_: ()| {
        enregistrer_categorie(
            ecriture,
            Some(id),
            code.get_value(),
            libelle.get_untracked(),
            actif.get_untracked(),
            ordre,
        );
    });
    view! {
        <fieldset class="pile carte">
            <legend>{c.libelle}</legend>
            <ChampTexte id=format!("cat-f-{id}") libelle="Intitulé" valeur=libelle/>
            <Case id=format!("cat-fa-{id}") libelle="Proposé" coche=actif/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
        </fieldset>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duree_vide_ou_en_minutes() {
        assert_eq!(duree(" "), Ok(None));
        assert_eq!(duree("90"), Ok(Some(90)));
        assert!(duree("1 h").is_err());
    }

    #[test]
    fn une_ligne_ajoutee_se_place_a_la_fin() {
        assert_eq!(rang_suivant([0, 30, 10].into_iter()), 40);
        assert_eq!(rang_suivant(std::iter::empty()), 0);
        assert_eq!(rang_suivant([999].into_iter()), 999);
    }
}
