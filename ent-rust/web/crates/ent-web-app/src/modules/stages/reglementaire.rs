//! Contrôles réglementaires (socle 39, lot ST2) : compléments d'un dossier (dérogations, avis d'aptitude,
//! habilitation, gratification, nuit d'un majeur), déclarations de l'établissement, avis à rendre par
//! l'infirmerie et parapheur trié par départ. Le serveur juge ; l'écran affiche ses refus tels quels.

use chrono::NaiveDate;
use ent_types::stages_reglementaire::{
    AjouterHabilitationBody, DeclarerDerogationBody, DerogerExigenceBody, ModifierReglementBody,
    NouvelleGratificationBody, ReglementStageDto, AVIS_APTITUDE,
};
use ent_web_ui::{Alerte, Badge, Bouton, Case, ChampTexte, Niveau, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn date(t: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(t.trim(), "%Y-%m-%d").ok()
}

fn optionnel(t: &str) -> Option<String> {
    let t = t.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// `4,50` ou `4.5` → 450 centimes ; vide → aucune clause.
fn centimes(t: &str) -> Result<Option<i32>, &'static str> {
    let t = t.trim().replace(',', ".");
    if t.is_empty() {
        return Ok(None);
    }
    match t.parse::<f64>() {
        Ok(v) if v > 0.0 && v <= 1000.0 => Ok(Some((v * 100.0).round() as i32)),
        _ => Err("Le montant horaire est invalide."),
    }
}

fn libelle_risque(niveau: &str) -> (&'static str, TonEtat) {
    match niveau {
        "eleve" => ("Risque élevé", TonEtat::Mal),
        "moyen" => ("Risque moyen", TonEtat::Neutre),
        _ => ("Risque faible", TonEtat::Ok),
    }
}

fn libelle_facteur(f: &str) -> &'static str {
    match f {
        "mineur" => "élève mineur",
        "travaux_reglementes" => "travaux réglementés",
        "organisme_nouveau" => "organisme jamais accueilli",
        "pas_de_visite" => "aucune visite prévue",
        _ => "autre",
    }
}

fn facteurs(f: &[String]) -> String {
    f.iter()
        .map(|x| libelle_facteur(x))
        .collect::<Vec<_>>()
        .join(", ")
}

fn libelle_avis(a: Option<&str>) -> &'static str {
    a.and_then(|a| AVIS_APTITUDE.iter().find(|(c, _)| *c == a))
        .map_or("En attente", |(_, l)| *l)
}

#[component]
pub fn SectionReglementaire(id: Uuid, modifiable: bool, ecriture: Ecriture) -> impl IntoView {
    let reglement =
        LocalResource::new(move || async move { session::client().stages_reglement(id).await });
    view! {
        <section class="stg-groupe" aria-labelledby="stg-h-reglement">
            <h2 id="stg-h-reglement">"Contrôles réglementaires"</h2>
            {move || match reglement.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des contrôles…"/> }.into_any(),
                Some(Err(_)) => view! { <p class="texte-attenue">"Les compléments réglementaires ne sont pas disponibles."</p> }.into_any(),
                Some(Ok(r)) => view! { <Complements r=r modifiable=modifiable ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Complements(r: ReglementStageDto, modifiable: bool, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let (id, version) = (r.stage_id, r.version);
    let description = RwSignal::new(r.travaux_description.clone().unwrap_or_default());
    let organisme = RwSignal::new(
        r.derogation_organisme_le
            .map(|d| d.to_string())
            .unwrap_or_default(),
    );
    let habilitation = RwSignal::new(r.habilitation_requise);
    let montant = RwSignal::new(
        r.gratification_horaire_centimes
            .map(|m| format!("{},{:02}", m / 100, m % 100))
            .unwrap_or_default(),
    );
    let minutes = RwSignal::new(if r.derogation_duree_minutes > 0 {
        r.derogation_duree_minutes.to_string()
    } else {
        String::new()
    });
    let reference = RwSignal::new(r.derogation_duree_reference.clone().unwrap_or_default());
    let titre = RwSignal::new(String::new());
    let delivree = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let carnet = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let desactive = Signal::derive(move || !modifiable);

    let enregistrer = move |_| {
        let gratification = match centimes(&montant.get()) {
            Ok(m) => m,
            Err(e) => return ecriture.erreur.set(Some(e.to_string())),
        };
        let supplement = match minutes.get().trim() {
            "" => 0,
            t => match t.parse::<i16>() {
                Ok(m) => m,
                Err(_) => {
                    return ecriture
                        .erreur
                        .set(Some("Le nombre de minutes est invalide.".into()))
                }
            },
        };
        let corps = ModifierReglementBody {
            version,
            travaux_description: optionnel(&description.get()),
            derogation_organisme_le: date(&organisme.get()),
            habilitation_requise: habilitation.get(),
            gratification_horaire_centimes: gratification,
            derogation_duree_minutes: supplement,
            derogation_duree_reference: optionnel(&reference.get()),
        };
        ecriture.lancer(async move {
            session::client()
                .stages_modifier_reglement(id, &corps)
                .await
                .map(|_| "Compléments enregistrés.".to_string())
        });
    };
    let demander = move |_| {
        ecriture.lancer(async move {
            session::client()
                .stages_demander_aptitude(id)
                .await
                .map(|_| "Avis demandé à l'infirmerie.".to_string())
        });
    };
    let nuit = move |_| {
        ecriture.lancer(async move {
            session::client()
                .stages_autoriser_nuit(id, version)
                .await
                .map(|_| "Travail de nuit autorisé pour cet élève à sa majorité.".to_string())
        });
    };
    let ajouter = move |_| {
        let Some(le) = date(&delivree.get()) else {
            return ecriture
                .erreur
                .set(Some("La date de délivrance est invalide.".into()));
        };
        let corps = AjouterHabilitationBody {
            titre: titre.get(),
            delivree_le: le,
            valide_jusqu_au: date(&fin.get()),
            carnet_formation: carnet.get(),
            copie_reference: None,
        };
        ecriture.lancer(async move {
            session::client()
                .stages_ajouter_habilitation(id, &corps)
                .await
                .map(|_| "Habilitation enregistrée.".to_string())
        });
    };
    let deroger = move |code: &'static str| {
        let corps = DerogerExigenceBody {
            code: code.to_string(),
            motif: motif.get(),
        };
        ecriture.lancer(async move {
            session::client()
                .stages_deroger_exigence(id, &corps)
                .await
                .map(|()| "Exigence dérogée.".to_string())
        });
    };
    let (risque, ton) = libelle_risque(&r.risque_niveau);
    let nuit_le = r.nuit_autorisee_le;
    view! {
        <p>
            <Badge libelle=risque.to_string() ton=ton/>" "
            <span class="texte-attenue">{facteurs(&r.risque_facteurs)}</span>
        </p>
        <ul class="stg-liste">
            {r.aptitudes.iter().map(|a| view! {
                <li class="stg-carte">
                    {format!("Avis d'aptitude demandé le {} : {}", a.demandee_le.format("%d/%m/%Y"), libelle_avis(a.avis.as_deref()))}
                    {a.valide_jusqu_au.map(|d| format!(" (valable jusqu'au {})", d.format("%d/%m/%Y")))}
                </li>
            }).collect_view()}
            {r.habilitations.iter().map(|h| view! {
                <li class="stg-carte">
                    {format!("Habilitation {} du {}{}", h.titre, h.delivree_le.format("%d/%m/%Y"),
                        if h.carnet_formation { ", carnet de formation présent" } else { ", sans carnet de formation" })}
                </li>
            }).collect_view()}
        </ul>
        {move || moteur.get().a("stages.preparer").then(|| view! {
            <ChampTexte id="stg-reg-travaux" libelle="Travaux et machines prévus".to_string() valeur=description desactive=desactive/>
            <ChampTexte id="stg-reg-org" libelle="Dérogation de l'organisme déclarée le".to_string() valeur=organisme genre="date" desactive=desactive/>
            <Case id="stg-reg-hab" libelle="Habilitation électrique exigée" coche=habilitation desactive=desactive/>
            <ChampTexte id="stg-reg-grat" libelle="Gratification, montant par heure en euros (vide : aucune clause)".to_string() valeur=montant inputmode="decimal".to_string() desactive=desactive/>
            <ChampTexte id="stg-reg-min" libelle="Dérogation de durée : minutes en plus par semaine (300 au plus)".to_string() valeur=minutes inputmode="numeric".to_string() desactive=desactive/>
            <ChampTexte id="stg-reg-ref" libelle="Référence de l'inspection du travail".to_string() valeur=reference desactive=desactive/>
            <div class="stg-actions">
                {modifiable.then(|| view! {
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer les compléments"</Bouton>
                })}
                <Bouton variante=Variante::Secondaire on_click=Callback::new(demander)>"Demander l'avis d'aptitude"</Bouton>
            </div>
            <div class="stg-ligne">
                <ChampTexte id="stg-reg-h-titre" libelle="Titre de l'habilitation".to_string() valeur=titre/>
                <ChampTexte id="stg-reg-h-le" libelle="Délivrée le".to_string() valeur=delivree genre="date"/>
                <ChampTexte id="stg-reg-h-fin" libelle="Valable jusqu'au".to_string() valeur=fin genre="date"/>
            </div>
            <Case id="stg-reg-h-carnet" libelle="Carnet de formation présent" coche=carnet/>
            <div class="stg-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(ajouter)>"Ajouter l'habilitation"</Bouton>
            </div>
        })}
        {move || moteur.get().a("stages.parametrer").then(|| view! {
            {match nuit_le {
                Some(d) => view! { <p>{format!("Travail de nuit autorisé à la majorité (le {}).", d.format("%d/%m/%Y"))}</p> }.into_any(),
                None => view! {
                    <div class="stg-actions">
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(nuit)>"Autoriser le travail de nuit à la majorité"</Bouton>
                    </div>
                }.into_any(),
            }}
            <ChampTexte id="stg-reg-motif" libelle="Motif d'une dérogation (exigences recommandées seulement)".to_string() valeur=motif/>
            <div class="stg-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| deroger("periode"))>"Déroger : période"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| deroger("activites"))>"Déroger : activités"</Bouton>
            </div>
        })}
    }
}

/// STG-104 : déclarations de l'établissement et leur échéance.
#[component]
pub fn SectionDerogations() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().stages_derogations().await }
    });
    let le = RwSignal::new(String::new());
    let formations = RwSignal::new(String::new());
    let lieux = RwSignal::new(String::new());
    let declarer = move |_| {
        let Some(declaree_le) = date(&le.get()) else {
            return ecriture
                .erreur
                .set(Some("La date de déclaration est invalide.".into()));
        };
        let corps = DeclarerDerogationBody {
            declaree_le,
            formations: formations.get(),
            lieux: lieux.get(),
            reference: None,
        };
        ecriture.lancer(async move {
            session::client()
                .stages_declarer_derogation(&corps)
                .await
                .map(|_| "Déclaration enregistrée.".to_string())
        });
    };
    let ecrire = move || {
        let m = moteur.get();
        m.a("stages.parametrer") || m.a("stages.periodes.gerer")
    };
    view! {
        <h2 class="stg-titre-section">"Travaux réglementés : déclarations de l'établissement"</h2>
        <RetourEcriture ecriture=ecriture/>
        {move || liste.get().and_then(Result::ok).map(|l| view! {
            {l.is_empty().then(|| view! { <p class="texte-attenue">"Aucune déclaration : aucun travail réglementé n'est possible."</p> })}
            <ul class="stg-liste">
                {l.into_iter().map(|d| view! {
                    <li class="stg-carte">
                        <Badge libelle={if d.en_cours { "En cours".to_string() } else { "Échue".to_string() }}
                            ton={if d.en_cours { TonEtat::Ok } else { TonEtat::Mal }}/>" "
                        {format!("{} ({}), déclarée le {}, valable jusqu'au {}", d.formations, d.lieux,
                            d.declaree_le.format("%d/%m/%Y"), d.echeance.format("%d/%m/%Y"))}
                    </li>
                }).collect_view()}
            </ul>
        })}
        {move || ecrire().then(|| view! {
            <fieldset class="stg-groupe">
                <legend>"Nouvelle déclaration (valable 3 ans)"</legend>
                <ChampTexte id="stg-der-le" libelle="Déclarée le".to_string() valeur=le genre="date"/>
                <ChampTexte id="stg-der-form" libelle="Formations".to_string() valeur=formations/>
                <ChampTexte id="stg-der-lieux" libelle="Lieux".to_string() valeur=lieux/>
                <div class="stg-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(declarer)>"Enregistrer la déclaration"</Bouton>
                </div>
            </fieldset>
        })}
    }
}

/// Le minimum horaire de gratification, par date d'effet : la référence, et les versions de l'établissement.
#[component]
pub fn SectionGratification() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().stages_gratifications_minimales().await }
    });
    let depuis = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let source = RwSignal::new(String::new());
    let ajouter = move |_| {
        let Some(depuis) = date(&depuis.get()) else {
            return ecriture
                .erreur
                .set(Some("La date d'effet est invalide.".into()));
        };
        let horaire_min_centimes = match centimes(&montant.get()) {
            Ok(Some(m)) => m,
            Ok(None) => {
                return ecriture
                    .erreur
                    .set(Some("Indiquez le montant horaire.".into()))
            }
            Err(e) => return ecriture.erreur.set(Some(e.to_string())),
        };
        let corps = NouvelleGratificationBody {
            depuis,
            horaire_min_centimes,
            source: source.get(),
        };
        ecriture.lancer(async move {
            session::client()
                .stages_ajouter_gratification_minimale(&corps)
                .await
                .map(|_| "Minimum enregistré.".to_string())
        });
    };
    view! {
        <h2 class="stg-titre-section">"Gratification : minimum horaire"</h2>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des minimums…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="stg-liste">
                    {l.into_iter().map(|g| view! {
                        <li class="stg-carte">
                            {g.en_vigueur.then(|| view! { <Badge libelle="En vigueur" ton=TonEtat::Ok/>" " })}
                            {format!(
                                "{},{:02} € de l'heure depuis le {}{}. {}",
                                g.horaire_min_centimes / 100,
                                g.horaire_min_centimes % 100,
                                g.depuis.format("%d/%m/%Y"),
                                if g.version > 0 { " (saisi par l'établissement)" } else { "" },
                                g.source
                            )}
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        {move || moteur.get().a("stages.parametrer").then(|| view! {
            <fieldset class="stg-groupe">
                <legend>"Nouveau minimum"</legend>
                <ChampTexte id="stg-gra-le" libelle="À partir du".to_string() valeur=depuis genre="date"/>
                <ChampTexte id="stg-gra-min" libelle="Montant horaire (€)".to_string() valeur=montant inputmode="decimal".to_string()/>
                <ChampTexte id="stg-gra-src" libelle="Texte officiel".to_string() valeur=source/>
                <div class="stg-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(ajouter)>"Ajouter ce minimum"</Bouton>
                </div>
            </fieldset>
        })}
    }
}

/// STG-173 : les avis à rendre (infirmerie). Aucun motif médical n'est demandé ni conservé.
#[component]
pub fn SectionAptitudes() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().stages_aptitudes().await }
    });
    view! {
        <section class="stg-groupe" aria-labelledby="stg-h-aptitudes">
            <h2 id="stg-h-aptitudes">"Avis d'aptitude à rendre"</h2>
            <RetourEcriture ecriture=ecriture/>
            <Alerte niveau=Niveau::Info titre="Seuls « apte », « non apte » ou « à revoir » sont enregistrés : aucun motif médical."/>
            {move || liste.get().and_then(Result::err).map(|e| view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            })}
            {move || liste.get().and_then(Result::ok).map(|l| view! {
                {l.is_empty().then(|| view! { <p class="texte-attenue">"Aucun avis en attente."</p> })}
                <ul class="stg-liste">
                    {l.into_iter().map(|a| {
                        let demande = a.id;
                        view! {
                            <li class="stg-carte">
                                <p>{format!("{} {} : {}", a.eleve_prenom, a.eleve_nom,
                                    a.travaux_description.clone().unwrap_or_else(|| "travaux réglementés".to_string()))}</p>
                                <div class="stg-actions">
                                    {AVIS_APTITUDE.iter().map(|(code, libelle)| {
                                        let (code, libelle) = (*code, *libelle);
                                        view! {
                                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                session::client()
                                                    .stages_rendre_aptitude(demande, code)
                                                    .await
                                                    .map(|()| "Avis enregistré.".to_string())
                                            }))>{libelle}</Bouton>
                                        }
                                    }).collect_view()}
                                </div>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
        </section>
    }
}

/// STG-343 : conventions à valider ou à signer, par date de départ, avec leur risque.
#[component]
pub fn SectionParapheur() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().stages_parapheur().await });
    view! {
        {move || liste.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <section class="stg-groupe" aria-labelledby="stg-h-parapheur">
                <h2 id="stg-h-parapheur">"Parapheur"</h2>
                <ul class="stg-liste">
                    {l.into_iter().map(|p| {
                        let (risque, ton) = libelle_risque(&p.risque_niveau);
                        view! {
                            <li class="stg-carte">
                                <Badge libelle=risque.to_string() ton=ton/>" "
                                <a href=format!("/web/stages/dossiers/{}", p.stage_id)>
                                    {format!("{} {}", p.eleve_prenom, p.eleve_nom)}
                                </a>
                                {p.organisme.map(|o| format!(" · {o}"))}
                                {p.du.map(|d| format!(" · départ le {}", d.format("%d/%m/%Y")))}
                                <span class="texte-attenue">{format!(" · {}", facteurs(&p.risque_facteurs))}</span>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn montant_saisi_en_centimes() {
        assert_eq!(centimes(""), Ok(None));
        assert_eq!(centimes("4,50"), Ok(Some(450)));
        assert_eq!(centimes(" 4.5 "), Ok(Some(450)));
        assert!(centimes("abc").is_err() && centimes("-1").is_err());
    }
}
