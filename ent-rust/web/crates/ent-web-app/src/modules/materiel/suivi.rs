//! Traitement des demandes d'intervention (RSM-167 à 179) et fiche des biens : salle, garantie, valeur
//! (RSM-103, 106, 114, 116). Le serveur juge des droits : qui gère voit tout, un agent voit ce qui lui est confié.

use chrono::NaiveDate;
use ent_types::materiel_suivi::{
    BienFicheDto, DureePretDto, EtatLieuxSaisieDto, FicheBienDto, MouvementStockDto,
    SalleMaterielDto, StockDto, StockSaisieDto, TraitementDto, TraitementSaisieDto,
};
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;

fn euros(c: i64) -> String {
    format!("{},{:02}", c / 100, c % 100)
}

/// « 12 », « 12,5 » ou « 12.50 » en centimes ; vide : rien.
fn centimes(saisie: &str) -> Result<Option<i64>, String> {
    let t = saisie.trim().replace(',', ".");
    if t.is_empty() {
        return Ok(None);
    }
    let (e, d) = t.split_once('.').unwrap_or((&t, ""));
    if e.is_empty() || d.len() > 2 || !e.chars().chain(d.chars()).all(|c| c.is_ascii_digit()) {
        return Err("Montant en euros, par exemple 12 ou 12,50.".to_string());
    }
    format!("{e}{d:0<2}")
        .parse()
        .map(Some)
        .map_err(|_| "Montant trop grand.".to_string())
}

/// Liste des immobilisés pour la comptabilité : au-dessus de 800 euros HT, seuil usuel.
const SEUIL_IMMOBILISATION: i64 = 80_000;

/// Une cellule de tableur, neutralisée si elle commence comme une formule.
fn cellule(t: &str) -> String {
    let t = t.replace('"', "\"\"");
    let garde = if t.starts_with(['=', '+', '-', '@', '\t']) {
        "'"
    } else {
        ""
    };
    format!("\"{garde}{t}\"")
}

fn export_immobilises(l: &[BienFicheDto]) -> String {
    let mut s = String::from("\u{feff}etiquette;libelle;salle;acquis_le;valeur\r\n");
    for b in l
        .iter()
        .filter(|b| b.valeur_centimes.is_some_and(|v| v >= SEUIL_IMMOBILISATION))
    {
        let ligne = [
            cellule(&b.etiquette),
            cellule(&b.libelle),
            cellule(b.salle.as_deref().unwrap_or("")),
            b.acquis_le.map(|d| d.to_string()).unwrap_or_default(),
            euros(b.valeur_centimes.unwrap_or(0)),
        ];
        s.push_str(&ligne.join(";"));
        s.push_str("\r\n");
    }
    let code: String = s
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    format!("data:text/csv;charset=utf-8,{code}")
}

#[component]
pub fn Traitements(gerer: bool) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().materiel_traitements().await }
    });
    let recherche = RwSignal::new(String::new());
    let agents = LocalResource::new(move || {
        let q = recherche.get();
        async move {
            if !gerer || q.trim().chars().count() < 2 {
                return Ok(Vec::new());
            }
            session::client().materiel_emprunteurs(&q).await
        }
    });
    let choix = Signal::derive(move || {
        agents
            .get()
            .and_then(|r| r.ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|a| a.genre == "agent")
            .map(|a| {
                let nom = format!("{} {}", a.prenom.unwrap_or_default(), a.nom);
                (a.id, nom.trim().to_string())
            })
            .collect::<Vec<_>>()
    });
    view! {
        <section aria-labelledby="mat-traitements">
            <h2 id="mat-traitements" class="vs-section-titre">{if gerer { "Traitement des demandes" } else { "Ce qui m'est confié" }}</h2>
            <RetourEcriture ecriture=ecriture/>
            {gerer.then(|| view! { <ChampTexte id="mat-agent-q" libelle="Chercher la personne à qui confier (2 lettres au moins)" valeur=recherche genre="search"/> })}
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Rien à traiter."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|d| view! { <Traitement d=d gerer=gerer agents=choix ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

fn resume(d: &TraitementDto) -> String {
    let mut s = format!("{} : {}", d.ou, d.description);
    s.push_str(&format!(
        " · {} · depuis le {}",
        d.urgence,
        date_longue(d.cree_le.date_naive())
    ));
    if d.en_retard {
        s.push_str(" · DÉLAI DÉPASSÉ");
    }
    if let Some(n) = &d.affecte_nom {
        s.push_str(&format!(" · confiée à {n}"));
    }
    if let Some(m) = &d.attente_motif {
        s.push_str(&format!(" · en attente : {m}"));
    }
    if let (Some(a), Some(le)) = (&d.transmise_a, d.transmise_le) {
        s.push_str(&format!(" · transmise à {a} le {}", date_longue(le)));
    }
    s
}

#[component]
fn Traitement(
    d: TraitementDto,
    gerer: bool,
    agents: Signal<Vec<(Uuid, String)>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = d.id;
    let texte = resume(&d);
    let affecte = RwSignal::new(d.affecte_user_id.map(|u| u.to_string()).unwrap_or_default());
    let attente = RwSignal::new(d.attente_motif.clone().unwrap_or_default());
    let minutes = RwSignal::new(d.temps_minutes.map(|m| m.to_string()).unwrap_or_default());
    let cout = RwSignal::new(d.cout_centimes.map(euros).unwrap_or_default());
    let transmise = RwSignal::new(d.transmise_a.clone().unwrap_or_default());
    let actuel = (d.affecte_user_id, d.affecte_nom.clone());
    view! {
        <li class="voy-ligne">
            <span>{texte}</span>
            <details>
                <summary>"Traiter"</summary>
                {gerer.then(|| {
                    let actuel = actuel.clone();
                    view! {
                        {move || {
                            let mut options = vec![(String::new(), "Personne".to_string())];
                            if let (Some(u), Some(n)) = (actuel.0, actuel.1.clone()) {
                                options.push((u.to_string(), n));
                            }
                            options.extend(agents.get().into_iter().filter(|(u, _)| Some(*u) != actuel.0).map(|(u, n)| (u.to_string(), n)));
                            view! { <Selection id=format!("mat-affecte-{id}") libelle="Confiée à" valeur=affecte options=options/> }
                        }}
                        <ChampTexte id=format!("mat-transmise-{id}") libelle="Transmise à (collectivité, prestataire)" valeur=transmise/>
                    }
                })}
                <ChampTexte id=format!("mat-attente-{id}") libelle="En attente de (pièce, devis…)" valeur=attente/>
                <ChampTexte id=format!("mat-minutes-{id}") libelle="Temps passé (minutes)" valeur=minutes genre="number" inputmode="numeric"/>
                <ChampTexte id=format!("mat-cout-{id}") libelle="Coût en euros" valeur=cout inputmode="decimal"/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let cout_centimes = match centimes(&cout.get_untracked()) {
                        Ok(c) => c,
                        Err(m) => {
                            ecriture.erreur.set(Some(m));
                            return;
                        }
                    };
                    let s = TraitementSaisieDto {
                        affecte_user_id: Uuid::parse_str(&affecte.get_untracked()).ok(),
                        attente_motif: attente.get_untracked(),
                        temps_minutes: minutes.get_untracked().trim().parse().ok(),
                        cout_centimes,
                        transmise_a: transmise.get_untracked(),
                    };
                    ecriture.lancer(async move {
                        session::client().materiel_traiter(id, &s).await?;
                        Ok("Demande mise à jour.".to_string())
                    })
                })>"Enregistrer"</Bouton>
            </details>
        </li>
    }
}

/// Qui gère : salle, garantie et valeur de chaque bien, fins de garantie proches, export des immobilisés.
#[component]
pub fn Fiches(aujourdhui: NaiveDate) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let fiches = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().materiel_fiches().await }
    });
    let salles = LocalResource::new(|| async { session::client().materiel_salles().await });
    let filtre = RwSignal::new(String::new());
    let choisi = RwSignal::new(String::new());
    view! {
        <section aria-labelledby="mat-fiches">
            <h2 id="mat-fiches" class="vs-section-titre">"Salles, garanties et valeurs"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match (fiches.get(), salles.get()) {
                (Some(Ok(l)), Some(Ok(s))) => {
                    let limite = aujourdhui + chrono::Duration::days(60);
                    let proches: Vec<String> = l
                        .iter()
                        .filter(|b| b.garantie_fin.is_some_and(|f| f >= aujourdhui && f <= limite))
                        .map(|b| format!("{} {} : {}", b.etiquette, b.libelle, b.garantie_fin.map(date_longue).unwrap_or_default()))
                        .collect();
                    let immobilises_data = export_immobilises(&l);
                    let q = filtre.get().to_lowercase();
                    let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir un bien…".to_string()))
                        .chain(
                            l.iter()
                                .filter(|b| q.is_empty() || format!("{} {} {}", b.etiquette, b.libelle, b.salle.as_deref().unwrap_or("")).to_lowercase().contains(&q))
                                .take(100)
                                .map(|b| (b.id.to_string(), format!("{} {} ({})", b.etiquette, b.libelle, b.salle.as_deref().unwrap_or("sans salle")))),
                        )
                        .collect();
                    let id = Uuid::parse_str(&choisi.get()).ok();
                    let courant = l.iter().find(|b| Some(b.id) == id).cloned();
                    view! {
                        {(!proches.is_empty()).then(|| view! {
                            <p>"Garanties qui finissent dans les deux mois :"</p>
                            <ul class="voy-liste voy-liste--simple">{proches.into_iter().map(|t| view! { <li>{t}</li> }).collect_view()}</ul>
                        })}
                        <ChampTexte id="mat-fiche-q" libelle="Filtrer (étiquette, nom, salle)" valeur=filtre genre="search"/>
                        <Selection id="mat-fiche-bien" libelle="Bien" valeur=choisi options=options/>
                        {courant.map(|b| view! { <Fiche b=b salles=s.clone() ecriture=ecriture/> })}
                        <p><a href=immobilises_data download="immobilises.csv">"Exporter les biens de 800 euros et plus (CSV)"</a></p>
                    }.into_any()
                }
                (Some(Err(e)), _) | (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiches.refetch())/> }.into_any(),
                _ => view! { <Squelette lignes=2 libelle="Chargement des biens…"/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Fiche(b: BienFicheDto, salles: Vec<SalleMaterielDto>, ecriture: Ecriture) -> impl IntoView {
    let id = b.id;
    let salle = RwSignal::new(b.salle_id.map(|s| s.to_string()).unwrap_or_default());
    let garantie = RwSignal::new(b.garantie_fin.map(|d| d.to_string()).unwrap_or_default());
    let valeur = RwSignal::new(b.valeur_centimes.map(euros).unwrap_or_default());
    let options: Vec<(String, String)> =
        std::iter::once((String::new(), "Aucune salle".to_string()))
            .chain(salles.into_iter().map(|s| (s.id.to_string(), s.libelle)))
            .collect();
    view! {
        <Selection id="mat-fiche-salle" libelle="Salle" valeur=salle options=options/>
        <ChampTexte id="mat-fiche-garantie" libelle="Fin de garantie ou de support" valeur=garantie genre="date"/>
        <ChampTexte id="mat-fiche-valeur" libelle="Valeur d'achat en euros" valeur=valeur inputmode="decimal"/>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            let valeur_centimes = match centimes(&valeur.get_untracked()) {
                Ok(c) => c,
                Err(m) => {
                    ecriture.erreur.set(Some(m));
                    return;
                }
            };
            let f = FicheBienDto {
                salle_id: Uuid::parse_str(&salle.get_untracked()).ok(),
                garantie_fin: garantie.get_untracked().parse().ok(),
                valeur_centimes,
            };
            ecriture.lancer(async move {
                session::client().materiel_bien_fiche(id, &f).await?;
                Ok("Fiche enregistrée.".to_string())
            })
        })>"Enregistrer la fiche"</Bouton>
    }
}

/// Durée de prêt habituelle par catégorie : elle préremplit la date de retour.
#[component]
pub fn DureesPret() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let durees = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().materiel_durees_pret().await }
    });
    let categorie = RwSignal::new(super::modele::CATEGORIES[0].0.to_string());
    let jours = RwSignal::new(String::new());
    view! {
        <details>
            <summary>"Durées de prêt habituelles"</summary>
            <RetourEcriture ecriture=ecriture/>
            {move || durees.get().and_then(|r| r.ok()).map(|l| view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|d| view! {
                        <li class="voy-ligne"><span>{format!("{} : {} jour(s)", super::modele::libelle_categorie(&d.categorie), d.jours.unwrap_or_default())}</span></li>
                    }).collect_view()}
                </ul>
            })}
            <Selection id="mat-duree-cat" libelle="Catégorie" valeur=categorie
                options={super::modele::CATEGORIES.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
            <ChampTexte id="mat-duree-jours" libelle="Durée en jours (vide : aucune)" valeur=jours genre="number" inputmode="numeric"/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let texte = jours.get_untracked();
                let n = match texte.trim() {
                    "" => None,
                    t => match t.parse::<i32>() {
                        Ok(n) => Some(n),
                        Err(_) => {
                            ecriture.erreur.set(Some("Indiquez un nombre de jours.".to_string()));
                            return;
                        }
                    },
                };
                let d = DureePretDto { categorie: categorie.get_untracked(), jours: n };
                ecriture.lancer(async move {
                    session::client().materiel_duree_pret_regler(&d).await?;
                    Ok("Durée enregistrée.".to_string())
                })
            })>"Enregistrer"</Bouton>
        </details>
    }
}

/// Fournitures suivies en quantité : ce qui passe sous le seuil vient en tête.
#[component]
pub fn Stocks() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().materiel_stocks().await }
    });
    let nom = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let quantite = RwSignal::new("0".to_string());
    let seuil = RwSignal::new("0".to_string());
    view! {
        <section aria-labelledby="mat-stocks">
            <h2 id="mat-stocks" class="vs-section-titre">"Fournitures en quantité"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des fournitures…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|s| view! { <LigneStock s=s ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <details>
                <summary>"Ajouter une fourniture"</summary>
                <ChampTexte id="mat-stock-nom" libelle="Nom" valeur=nom/>
                <ChampTexte id="mat-stock-lieu" libelle="Rangement (facultatif)" valeur=lieu/>
                <ChampTexte id="mat-stock-qte" libelle="Quantité présente" valeur=quantite genre="number" inputmode="numeric"/>
                <ChampTexte id="mat-stock-seuil" libelle="Seuil à réapprovisionner" valeur=seuil genre="number" inputmode="numeric"/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let (Ok(q), Ok(se)) = (quantite.get_untracked().trim().parse::<i32>(), seuil.get_untracked().trim().parse::<i32>()) else {
                        ecriture.erreur.set(Some("Indiquez des nombres entiers.".to_string()));
                        return;
                    };
                    let s = StockSaisieDto { libelle: nom.get_untracked(), lieu: lieu.get_untracked(), quantite: q, seuil: se };
                    ecriture.lancer(async move {
                        session::client().materiel_stock_creer(&s).await?;
                        nom.set(String::new());
                        Ok("Fourniture ajoutée.".to_string())
                    })
                })>"Ajouter"</Bouton>
            </details>
        </section>
    }
}

#[component]
fn LigneStock(s: StockDto, ecriture: Ecriture) -> impl IntoView {
    let id = s.id;
    let nombre = RwSignal::new(String::new());
    let mut texte = format!("{} : {}", s.libelle, s.quantite);
    if !s.lieu.is_empty() {
        texte.push_str(&format!(" · {}", s.lieu));
    }
    if s.quantite <= s.seuil {
        texte.push_str(" · À RÉAPPROVISIONNER");
    }
    let bouger = move |sens: i32| {
        let Some(n) = nombre
            .get_untracked()
            .trim()
            .parse::<i32>()
            .ok()
            .filter(|n| *n > 0)
        else {
            ecriture.erreur.set(Some("Indiquez combien.".to_string()));
            return;
        };
        let m = MouvementStockDto {
            delta: sens * n,
            motif: String::new(),
        };
        ecriture.lancer(async move {
            session::client().materiel_stock_mouvement(id, &m).await?;
            Ok("Stock mis à jour.".to_string())
        })
    };
    view! {
        <li class="voy-ligne">
            <span>{texte}</span>
            <ChampTexte id=format!("mat-stock-n-{id}") libelle="Combien" valeur=nombre genre="number" inputmode="numeric"/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| bouger(1))>"Entrée"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| bouger(-1))>"Sortie"</Bouton>
        </li>
    }
}

/// États des lieux d'une chambre ou d'un local, avec le constat d'un second personnel.
#[component]
pub fn EtatsLieux() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().materiel_etats_lieux().await }
    });
    let lieu = RwSignal::new(String::new());
    let moment = RwSignal::new("entree".to_string());
    let observations = RwSignal::new(String::new());
    // Chambre choisie dans la liste ; vide : le lieu est saisi à la main.
    let chambre = RwSignal::new(None::<uuid::Uuid>);
    let ouvert = RwSignal::new(false);
    let chambres = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .materiel_chambres_etats()
                .await
                .unwrap_or_default()
        }
    });
    view! {
        <section aria-labelledby="mat-etats-lieux">
            <h2 id="mat-etats-lieux" class="vs-section-titre">"États des lieux"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || liste.get().and_then(|r| r.ok()).map(|l| view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|e| {
                        let id = e.id;
                        let quand = if e.moment == "entree" { "Entrée" } else { "Sortie" };
                        let second = e.contre_signe_par.map(|n| format!(" · constaté aussi par {n}")).unwrap_or_default();
                        let texte = format!("{} · {quand} du {} par {}{second} : {}", e.lieu, date_longue(e.fait_le.date_naive()), e.fait_par, e.observations);
                        view! {
                            <li class="voy-ligne">
                                <span>{texte}</span>
                                {e.a_contresigner.then(|| view! {
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().materiel_etat_lieux_contresigner(id).await?;
                                            Ok("Constat ajouté.".to_string())
                                        })
                                    })>"Je l'ai constaté aussi"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
            {move || chambres.get().filter(|l| !l.is_empty()).map(|l| {
                let entrees = l.iter().filter(|c| c.occupants > 0 && c.entree_le.is_none()).count();
                let sorties = l.iter().filter(|c| c.entree_le.is_some() && c.sortie_le.is_none()).count();
                view! {
                    <details>
                        <summary>{format!("Chambres de l'internat : {entrees} entrée(s) et {sorties} sortie(s) à faire")}</summary>
                        <ul class="voy-liste voy-liste--simple">
                            {l.into_iter().map(|c| {
                                let id = c.chambre_id;
                                let nom = c.libelle.clone();
                                let etat = |d: Option<chrono::DateTime<chrono::Utc>>| d.map(|d| date_longue(d.date_naive())).unwrap_or_else(|| "à faire".into());
                                let texte = format!("{} ({} occupant(s)) · entrée : {} · sortie : {}", c.libelle, c.occupants, etat(c.entree_le), etat(c.sortie_le));
                                let m = if c.entree_le.is_none() { "entree" } else { "sortie" };
                                view! {
                                    <li class="voy-ligne">
                                        <span>{texte}</span>
                                        <Bouton variante=Variante::Discret libelle_accessible=format!("État des lieux de la chambre {nom}") on_click=Callback::new(move |_| {
                                            chambre.set(Some(id));
                                            lieu.set(format!("Chambre {nom}"));
                                            moment.set(m.to_string());
                                            ouvert.set(true);
                                        })>"Faire l'état des lieux"</Bouton>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    </details>
                }
            })}
            <details prop:open=move || ouvert.get()>
                <summary>"Faire un état des lieux"</summary>
                <ChampTexte id="mat-edl-lieu" libelle="Chambre ou local" valeur=lieu/>
                <Selection id="mat-edl-moment" libelle="Moment" valeur=moment
                    options={vec![("entree".to_string(), "Entrée".to_string()), ("sortie".to_string(), "Sortie".to_string())]}/>
                <ZoneTexte id="mat-edl-obs" libelle="État constaté (sans nom d'élève)" valeur=observations/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    // Un lieu retapé à la main n'est plus la chambre choisie.
                    let choisie = chambre.get_untracked().filter(|_| lieu.get_untracked().starts_with("Chambre "));
                    let e = EtatLieuxSaisieDto { chambre_id: choisie, lieu: lieu.get_untracked(), moment: moment.get_untracked(), observations: observations.get_untracked() };
                    ecriture.lancer(async move {
                        session::client().materiel_etat_lieux_creer(&e).await?;
                        observations.set(String::new());
                        chambre.set(None);
                        Ok("État des lieux enregistré.".to_string())
                    })
                })>"Enregistrer"</Bouton>
            </details>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn montants_et_export() {
        assert_eq!(centimes(" 1 "), Ok(Some(100)));
        assert_eq!(centimes("12,5"), Ok(Some(1250)));
        assert_eq!(centimes(""), Ok(None));
        assert!(centimes("-1").is_err());
        assert_eq!(cellule("=x"), "\"'=x\"");
        assert!(export_immobilises(&[]).starts_with("data:text/csv;charset=utf-8,"));
    }
}
