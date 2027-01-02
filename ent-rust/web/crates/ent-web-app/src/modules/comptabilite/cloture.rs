//! Clôture, comptes annuels, sceaux, reprise et synthèse analytique (socle 48, lots CG13a, CG13b, CG16a, CG18 et CG11).
//! L'écran n'ajoute aucune règle : droits `comptabilite.*`, contrôles de clôture, équilibre du bilan, signature des sceaux, écart zéro
//! de la reprise et calcul des coûts de revient sont ceux du serveur.

use ent_types::comptabilite::{
    ActeComptableDto, ControleClotureDto, EtatAnnuelDto, LigneRepriseBody, PreclotureDto,
    ReprendreBalanceBody, SceauControleDto, SyntheseSectionDto,
};
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

/// « 12/01/2027 à 10 h 30 · Ana Diaz · sceau posé » : un acte du journal, en mots.
pub fn ligne_acte(a: &ActeComptableDto) -> String {
    let auteur = if a.acteur.is_empty() {
        "compte supprimé"
    } else {
        a.acteur.as_str()
    };
    let acte = a.action.replace('_', " ");
    let detail = a
        .detail
        .as_deref()
        .map(|d| format!(" ({d})"))
        .unwrap_or_default();
    format!("{} · {auteur} · {acte}{detail}", date_heure_paris(a.le))
}

/// CGA-353 : le journal des actes comptables, à la demande, et son export.
#[component]
pub fn JournalActes(rev: RwSignal<u32>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let ouvert = RwSignal::new(false);
    let actes = LocalResource::new(move || {
        let (o, _) = (ouvert.get(), rev.get());
        async move {
            if o {
                session::client().cg_journal_actes().await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    view! {
        <section aria-labelledby="cg-actes">
            <h2 id="cg-actes" class="vs-section-titre">"Journal des actes comptables"</h2>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Afficher ou masquer"</Bouton>
            {move || moteur.get().a("comptabilite.exporter").then(|| view! {
                <p><a href="/web/api/comptabilite/actes/csv" download="actes-comptables.csv">"Télécharger le journal (CSV)"</a></p>
            })}
            {move || ouvert.get().then(|| match actes.get() {
                None | Some(Ok(None)) => view! { <Squelette lignes=3 libelle="Chargement du journal…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| actes.refetch())/> }.into_any(),
                Some(Ok(Some(l))) if l.is_empty() => view! { <p class="texte-attenue">"Aucun acte."</p> }.into_any(),
                Some(Ok(Some(l))) => view! {
                    <ul class="voy-liste">
                        {l.iter().map(|a| view! { <li class="voy-ligne">{ligne_acte(a)}</li> }).collect_view()}
                    </ul>
                }.into_any(),
            })}
        </section>
    }
}

/// « Toutes les périodes sont closes : conforme » ou « … : à corriger (2 période(s) ouverte(s)) ».
pub fn ligne_controle(c: &ControleClotureDto) -> String {
    match (c.ok, c.detail.as_deref()) {
        (true, _) => format!("{} : conforme", c.libelle),
        (false, Some(d)) => format!("{} : à corriger ({d})", c.libelle),
        (false, None) => format!("{} : à corriger", c.libelle),
    }
}

pub fn phrase_preclo(p: &PreclotureDto) -> String {
    let sens = if p.resultat_centimes >= 0 {
        "excédent"
    } else {
        "déficit"
    };
    let verdict = if p.pret {
        "L'exercice peut être clos."
    } else {
        "L'exercice ne peut pas encore être clos."
    };
    format!(
        "{verdict} Résultat provisoire : {sens} de {}.",
        euros(p.resultat_centimes.abs())
    )
}

pub fn ligne_poste(etat_type: &str, libelle: &str, montant: i64, n1: Option<i64>) -> String {
    let _ = etat_type;
    match n1 {
        Some(m) => format!("{libelle} : {} (N-1 : {})", euros(montant), euros(m)),
        None => format!("{libelle} : {}", euros(montant)),
    }
}

pub fn phrase_sceau(c: &SceauControleDto) -> String {
    if c.conforme {
        format!(
            "Sceau {} du {} : conforme.",
            c.numero,
            c.scelle_le.format("%d/%m/%Y")
        )
    } else {
        format!(
            "Sceau {} du {} : {} anomalie(s) — {}",
            c.numero,
            c.scelle_le.format("%d/%m/%Y"),
            c.anomalies.len(),
            c.anomalies.join(" ; ")
        )
    }
}

pub fn ligne_synthese(s: &SyntheseSectionDto) -> String {
    let couts: Vec<String> = s
        .couts
        .iter()
        .map(|c| {
            format!(
                "{} {} → {} l'unité",
                c.quantite,
                c.unite,
                euros(c.cout_unitaire_centimes)
            )
        })
        .collect();
    let fin = if couts.is_empty() {
        String::new()
    } else {
        format!(" ; {}", couts.join(", "))
    };
    format!(
        "{} : charges {}, produits {}, résultat {}{fin}",
        s.section_libelle,
        euros(s.charges_centimes),
        euros(s.produits_centimes),
        euros(s.resultat_centimes)
    )
}

/// Balance d'ouverture saisie ou collée : une ligne par compte, `compte;tiers;débit;crédit` (tiers vide pour un compte sans tiers).
pub fn composer_reprise(
    reference: &str,
    total_debit: &str,
    total_credit: &str,
    texte: &str,
) -> Result<ReprendreBalanceBody, String> {
    let reference = reference.trim();
    if reference.is_empty() {
        return Err(
            "Référence de la balance obligatoire (par exemple « Balance du 31/08/2026 »).".into(),
        );
    }
    let td = centimes_depuis_saisie(total_debit)
        .map_err(|_| "Total des débits de la balance officielle obligatoire.".to_string())?;
    let tc = centimes_depuis_saisie(total_credit)
        .map_err(|_| "Total des crédits de la balance officielle obligatoire.".to_string())?;
    let mut lignes = Vec::new();
    for (i, l) in texte
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
    {
        let c: Vec<&str> = l.split(';').map(str::trim).collect();
        if c.len() != 4 || c[0].is_empty() {
            return Err(format!(
                "Ligne {} : format « compte;tiers;débit;crédit » attendu.",
                i + 1
            ));
        }
        let montant = |s: &str| {
            if s.is_empty() {
                Ok(0)
            } else {
                centimes_depuis_saisie(s)
            }
        };
        let debit = montant(c[2]).map_err(|_| format!("Ligne {} : débit invalide.", i + 1))?;
        let credit = montant(c[3]).map_err(|_| format!("Ligne {} : crédit invalide.", i + 1))?;
        if (debit == 0) == (credit == 0) {
            return Err(format!(
                "Ligne {} : un débit ou un crédit, pas les deux.",
                i + 1
            ));
        }
        lignes.push(LigneRepriseBody {
            compte_numero: c[0].to_string(),
            tiers_numero: (!c[1].is_empty()).then(|| c[1].to_string()),
            debit_centimes: debit,
            credit_centimes: credit,
        });
    }
    if lignes.is_empty() {
        return Err("La balance d'ouverture est vide.".into());
    }
    Ok(ReprendreBalanceBody {
        reference: reference.to_string(),
        total_debit_centimes: td,
        total_credit_centimes: tc,
        lignes,
    })
}

#[component]
pub fn Cloture(
    exercice: RwSignal<String>,
    rev: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let pre = LocalResource::new(move || {
        let (ex, _) = (exercice.get(), rev.get());
        async move {
            match Uuid::parse_str(&ex) {
                Ok(id) => session::client().cg_preparer_cloture(id).await.map(Some),
                Err(_) => Ok(None),
            }
        }
    });
    let comptes = LocalResource::new(move || {
        let (ex, _) = (exercice.get(), rev.get());
        async move {
            match Uuid::parse_str(&ex) {
                Ok(id) => session::client().cg_comptes_annuels(id).await,
                Err(_) => Ok(None::<EtatAnnuelDto>),
            }
        }
    });
    let sceaux = LocalResource::new(move || {
        let (ex, _) = (exercice.get(), rev.get());
        async move {
            match Uuid::parse_str(&ex) {
                Ok(id) => session::client().cg_controler_sceaux(id).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    let axe = RwSignal::new("activite".to_string());
    let synthese = LocalResource::new(move || {
        let (ex, a, _) = (exercice.get(), axe.get(), rev.get());
        async move {
            match Uuid::parse_str(&ex) {
                Ok(id) => session::client().cg_synthese(id, &a).await.map(Some),
                Err(_) => Ok(None),
            }
        }
    });
    let reference = RwSignal::new(String::new());
    let total_debit = RwSignal::new(String::new());
    let total_credit = RwSignal::new(String::new());
    let balance = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let exercice_id = move || Uuid::parse_str(&exercice.get_untracked());
    view! {
        <section aria-labelledby="cg-cloture">
            <h2 id="cg-cloture" class="vs-section-titre">"Clôture, comptes annuels et sceaux"</h2>
            <p class="texte-attenue">"La clôture génère les à-nouveaux de l'exercice suivant et rend l'exercice immuable. Les comptes annuels se calculent des écritures validées et se figent après la clôture. Un sceau fige la tête de chaque journal."</p>
            {move || moteur.get().a("comptabilite.lire").then(|| view! {
                <h3>"Pré-clôture"</h3>
                {move || match pre.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement des contrôles…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| pre.refetch())/> }.into_any(),
                    Some(Ok(None)) => view! { <p class="texte-attenue">"Choisissez un exercice."</p> }.into_any(),
                    Some(Ok(Some(p))) => view! {
                        <p>{phrase_preclo(&p)}</p>
                        <ul class="voy-liste voy-liste--simple">
                            {p.controles.iter().map(|c| view! { <li class="voy-ligne">{ligne_controle(c)}</li> }).collect_view()}
                        </ul>
                    }.into_any(),
                }}
                <h3>"Comptes annuels"</h3>
                {move || match comptes.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement des comptes annuels…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| comptes.refetch())/> }.into_any(),
                    Some(Ok(None)) => view! { <p class="texte-attenue">"Aucun compte annuel calculé pour cet exercice."</p> }.into_any(),
                    Some(Ok(Some(e))) => {
                        let (id, fige) = (e.id, e.etat == "fige");
                        view! {
                            <p>{format!("Version {} ({}) : actif {}, passif {}, résultat {}.", e.version, if fige { "figée" } else { "de travail" }, euros(e.total_actif_centimes), euros(e.total_passif_centimes), euros(e.resultat_centimes))}</p>
                            <ul class="voy-liste voy-liste--simple">
                                {e.lignes.iter().map(|l| view! { <li class="voy-ligne">{ligne_poste(&l.etat_type, &l.libelle, l.montant_centimes, l.montant_n1_centimes)}</li> }).collect_view()}
                            </ul>
                            {(!fige && moteur.get().a("comptabilite.parametrer")).then(|| view! {
                                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().cg_figer_comptes_annuels(id).await?;
                                        Ok("Comptes annuels figés.".to_string())
                                    })
                                })>"Figer ces comptes annuels"</Bouton>
                            })}
                        }.into_any()
                    }
                }}
                <h3>"Sceaux"</h3>
                {move || match sceaux.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement des sceaux…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| sceaux.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun sceau posé sur cet exercice."</p> }.into_any(),
                    Some(Ok(l)) => view! {
                        <ul class="voy-liste voy-liste--simple">
                            {l.iter().map(|c| view! { <li class="voy-ligne">{phrase_sceau(c)}</li> }).collect_view()}
                        </ul>
                    }.into_any(),
                }}
                <h3>"Synthèse analytique"</h3>
                <Selection id="cg-synthese-axe" libelle="Axe" valeur=axe options=vec![
                    ("activite".to_string(), "Activité".to_string()),
                    ("sejour".to_string(), "Séjour".to_string()),
                    ("pole".to_string(), "Pôle ou discipline".to_string()),
                    ("site".to_string(), "Site".to_string()),
                ]/>
                {move || match synthese.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement de la synthèse…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| synthese.refetch())/> }.into_any(),
                    Some(Ok(None)) => ().into_any(),
                    Some(Ok(Some(s))) => view! {
                        <ul class="voy-liste voy-liste--simple">
                            {s.sections.iter().map(|x| view! { <li class="voy-ligne">{ligne_synthese(x)}</li> }).collect_view()}
                        </ul>
                        <p class="texte-attenue">{format!("Non réparti sur cet axe : charges {}, produits {}.", euros(s.charges_non_reparties_centimes), euros(s.produits_non_repartis_centimes))}</p>
                    }.into_any(),
                }}
            })}
            {move || moteur.get().a("comptabilite.valider").then(|| view! {
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match exercice_id() {
                        Err(_) => erreur.set(Some("Choisissez un exercice.".into())),
                        Ok(id) => {
                            erreur.set(None);
                            ecriture.lancer(async move {
                                session::client().cg_generer_comptes_annuels(id).await?;
                                Ok("Comptes annuels calculés.".to_string())
                            })
                        }
                    }
                })>"Calculer les comptes annuels"</Bouton>
            })}
            {move || moteur.get().a("comptabilite.parametrer").then(|| view! {
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match exercice_id() {
                        Err(_) => erreur.set(Some("Choisissez un exercice.".into())),
                        Ok(id) => {
                            erreur.set(None);
                            ecriture.lancer(async move {
                                session::client().cg_sceller(id).await?;
                                Ok("Sceau posé.".to_string())
                            })
                        }
                    }
                })>"Poser un sceau"</Bouton>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match exercice_id() {
                        Err(_) => erreur.set(Some("Choisissez un exercice.".into())),
                        Ok(id) => {
                            erreur.set(None);
                            ecriture.lancer(async move {
                                let r = session::client().cg_cloturer_exercice(id).await?;
                                Ok(format!("Exercice clos ; à-nouveaux de {} ligne(s) dans l'exercice suivant.", r.nb_lignes))
                            })
                        }
                    }
                })>"Clôturer l'exercice"</Bouton>
                <h3>"Reprise de la balance d'ouverture"</h3>
                <p class="texte-attenue">"À la bascule, sur un exercice vierge : une ligne par compte de bilan, au format compte;tiers;débit;crédit. Les totaux de la balance de clôture officielle doivent correspondre."</p>
                <ChampTexte id="cg-reprise-ref" libelle="Référence de la balance" valeur=reference/>
                <ChampTexte id="cg-reprise-debit" libelle="Total des débits officiel (euros)" valeur=total_debit/>
                <ChampTexte id="cg-reprise-credit" libelle="Total des crédits officiel (euros)" valeur=total_credit/>
                <ZoneTexte id="cg-reprise-lignes" libelle="Lignes de la balance" valeur=balance/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match (exercice_id(), composer_reprise(&reference.get_untracked(), &total_debit.get_untracked(), &total_credit.get_untracked(), &balance.get_untracked())) {
                        (Err(_), _) => erreur.set(Some("Choisissez un exercice.".into())),
                        (_, Err(m)) => erreur.set(Some(m)),
                        (Ok(id), Ok(b)) => {
                            erreur.set(None);
                            ecriture.lancer(async move {
                                let r = session::client().cg_reprendre_balance(id, &b).await?;
                                Ok(format!("Balance reprise : {} ligne(s), {}.", r.nb_lignes, euros(r.total_centimes)))
                            })
                        }
                    }
                })>"Reprendre la balance"</Bouton>
            })}
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_reprise_se_compose_ligne_a_ligne() {
        let b = composer_reprise(
            "Balance du 31/08/2026",
            "1 200,00",
            "1 200,00",
            "411000;C000001;1200,00;\n101000;;;1200",
        )
        .unwrap();
        assert_eq!((b.total_debit_centimes, b.lignes.len()), (120_000, 2));
        assert_eq!(b.lignes[0].tiers_numero.as_deref(), Some("C000001"));
        assert_eq!(
            (
                b.lignes[1].tiers_numero.clone(),
                b.lignes[1].credit_centimes
            ),
            (None, 120_000)
        );
    }

    #[test]
    fn la_reprise_refuse_les_lignes_mal_formees() {
        assert!(composer_reprise("", "1", "1", "a;;1;").is_err());
        assert!(composer_reprise("r", "1", "1", "").is_err());
        assert!(composer_reprise("r", "1", "1", "411000;1;2")
            .unwrap_err()
            .contains("Ligne 1"));
        assert!(composer_reprise("r", "1", "1", "411000;;1;1")
            .unwrap_err()
            .contains("pas les deux"));
        assert!(composer_reprise("r", "x", "1", "411000;;1;").is_err());
    }

    #[test]
    fn phrases_lisibles() {
        let c = ControleClotureDto {
            code: "x".into(),
            libelle: "Périodes closes".into(),
            ok: false,
            detail: Some("2 ouvertes".into()),
        };
        assert_eq!(
            ligne_controle(&c),
            "Périodes closes : à corriger (2 ouvertes)"
        );
        assert_eq!(
            ligne_poste("bilan_actif", "Créances", 9_000, Some(0)),
            "Créances : 90,00\u{a0}€ (N-1 : 0,00\u{a0}€)"
        );
    }
}
