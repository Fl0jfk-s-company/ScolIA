//! Socle 17, AN4 : campagnes à attentes. L'auteur les déclare sur son brouillon, puis suit qui est à jour (par
//! classe), relance (automatique), imprime les coupons et exporte ; la famille voit ce qui est attendu de chaque
//! enfant et va répondre dans l'écran qui porte la réponse.

use chrono::NaiveDate;
use ent_types::publications::PublicationDto;
use ent_web_api::{AttenteDto, ChoixAttentesDto, CouponDto, SuiviAttentesDto};
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, Selection, Squelette, Taille, TonEtat, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub fn libelle_etat(e: &str) -> &'static str {
    match e {
        "fait" => "Fait",
        "en_cours" => "En contrôle",
        "partiel" => "Partiel",
        "refuse" => "À refaire",
        "non_concerne" | "sans_objet" => "Sans objet",
        "non_facture" => "Pas encore facturé",
        _ => "Attendu",
    }
}

pub fn libelle_synthese(s: &str) -> &'static str {
    match s {
        "a_jour" => "À jour",
        "en_partie" => "En partie",
        _ => "Rien fait",
    }
}

/// Construit une attente à partir de la saisie, ou dit ce qui manque.
pub fn composer_attente(
    type_attente: &str,
    libelle: &str,
    echeance: &str,
    reference: &str,
    relances: bool,
) -> Result<AttenteDto, &'static str> {
    let libelle = libelle.trim();
    if libelle.chars().count() < 3 {
        return Err("Nommer l'attente (3 signes au moins).");
    }
    let echeance =
        NaiveDate::parse_from_str(echeance, "%Y-%m-%d").map_err(|_| "Choisir une échéance.")?;
    let reference = reference.trim();
    let mut a = AttenteDto {
        type_attente: type_attente.to_string(),
        libelle: libelle.to_string(),
        echeance,
        relances_auto: relances,
        ..Default::default()
    };
    match type_attente {
        "prise_connaissance" => {}
        "formulaire" => {
            a.formulaire_id =
                Some(Uuid::parse_str(reference).map_err(|_| "Choisir un formulaire.")?)
        }
        "creneau" => {
            a.rencontre_id = Some(Uuid::parse_str(reference).map_err(|_| "Choisir une rencontre.")?)
        }
        "document" if !reference.is_empty() => a.type_piece = Some(reference.to_string()),
        "document" => return Err("Choisir un type de pièce."),
        "paiement" if reference.chars().count() >= 3 => {
            a.facture_libelle = Some(reference.to_string())
        }
        "paiement" => return Err("Indiquer le libellé exact de la ligne de facture."),
        _ => return Err("Type d'attente inconnu."),
    }
    Ok(a)
}

/// Bouton « Attentes » d'une campagne : édition en brouillon, suivi ensuite.
#[component]
pub fn AttentesCampagne(p: PublicationDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let brouillon = matches!(p.statut.as_str(), "brouillon" | "renvoyee");
    let ouvert = RwSignal::new(false);
    view! {
        <div>
            <Bouton
                variante=Variante::Secondaire
                taille=Taille::Compacte
                libelle_accessible=format!("Réponses attendues : {}", p.titre)
                on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))
            >
                {move || if ouvert.get() { "Masquer les réponses attendues" } else { "Réponses attendues" }}
            </Bouton>
            {move || ouvert.get().then(|| if brouillon {
                view! { <Edition id=id ecriture=ecriture/> }.into_any()
            } else {
                view! { <Suivi id=id ecriture=ecriture/> }.into_any()
            })}
        </div>
    }
}

#[component]
fn Edition(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let attentes =
        LocalResource::new(move || async move { session::client().attentes_publication(id).await });
    let choix = LocalResource::new(|| async { session::client().choix_attentes().await });
    let type_attente = RwSignal::new("formulaire".to_string());
    let libelle = RwSignal::new(String::new());
    let echeance = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let relances = RwSignal::new(true);
    let erreur = RwSignal::new(None::<&'static str>);
    let enregistrer = move |liste: Vec<AttenteDto>| {
        ecriture.lancer(async move {
            session::client().definir_attentes(id, &liste).await?;
            attentes.refetch();
            Ok("Réponses attendues enregistrées.".to_string())
        });
    };
    let ajouter = Callback::new(move |_| {
        match composer_attente(
            &type_attente.get_untracked(),
            &libelle.get_untracked(),
            &echeance.get_untracked(),
            &reference.get_untracked(),
            relances.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m)),
            Ok(a) => {
                erreur.set(None);
                let mut liste = attentes
                    .get_untracked()
                    .and_then(Result::ok)
                    .unwrap_or_default();
                liste.push(a);
                libelle.set(String::new());
                enregistrer(liste);
            }
        }
    });
    let options = move |c: &ChoixAttentesDto, t: &str| {
        let l = match t {
            "formulaire" => &c.formulaires,
            "document" => &c.types_piece,
            _ => &c.rencontres,
        };
        let mut o = vec![(String::new(), "— Choisir —".to_string())];
        o.extend(l.iter().map(|x| (x.id.clone(), x.libelle.clone())));
        o
    };
    view! {
        <section aria-label="Réponses attendues">
            {move || match attentes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| attentes.refetch())/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.iter().enumerate().map(|(i, a)| {
                            let reste: Vec<AttenteDto> = l.iter().enumerate()
                                .filter(|(j, _)| *j != i).map(|(_, x)| x.clone()).collect();
                            view! {
                                <li>
                                    {format!("{} (avant le {})", a.libelle, a.echeance.format("%d/%m/%Y"))}
                                    <Bouton
                                        variante=Variante::Secondaire
                                        taille=Taille::Compacte
                                        libelle_accessible=format!("Retirer « {} »", a.libelle)
                                        on_click=Callback::new(move |_| enregistrer(reste.clone()))
                                    >
                                        "Retirer"
                                    </Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <Selection id=format!("att-type-{id}") libelle="Ce qui est attendu" valeur=type_attente options=vec![
                ("formulaire".to_string(), "Un formulaire à remplir".to_string()),
                ("document".to_string(), "Une pièce à fournir".to_string()),
                ("creneau".to_string(), "Un rendez-vous à prendre".to_string()),
                ("paiement".to_string(), "Un paiement".to_string()),
                ("prise_connaissance".to_string(), "Une prise de connaissance".to_string()),
            ]/>
            <ChampTexte id=format!("att-libelle-{id}") libelle="Intitulé vu par la famille" valeur=libelle/>
            <ChampTexte id=format!("att-echeance-{id}") libelle="Échéance" valeur=echeance genre="date"/>
            {move || match type_attente.get().as_str() {
                "prise_connaissance" => ().into_any(),
                "paiement" => view! {
                    <ChampTexte id=format!("att-facture-{id}") libelle="Libellé exact de la ligne de facture" valeur=reference/>
                }.into_any(),
                t => match choix.get() {
                    Some(Ok(c)) => view! {
                        <Selection id=format!("att-ref-{id}") libelle="Lequel" valeur=reference options=options(&c, t)/>
                    }.into_any(),
                    _ => view! { <Squelette lignes=1 libelle="Chargement des choix…"/> }.into_any(),
                },
            }}
            <Case id=format!("att-relances-{id}") libelle="Relancer les non-répondants 7, 3 et 1 jours avant" coche=relances/>
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=ajouter>
                "Ajouter"
            </Bouton>
        </section>
    }
}

#[component]
fn Suivi(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let suivi =
        LocalResource::new(move || async move { session::client().suivi_attentes(id).await });
    let filtre = RwSignal::new(String::new());
    let coupons = RwSignal::new(None::<Vec<CouponDto>>);
    // Écriture à part : préparer les coupons ne modifie rien, la page ne se relit pas (sinon le panneau se referme
    // et les coupons disparaissent avant l'impression).
    let impression = Ecriture::nouveau(Callback::new(|_| {}));
    let imprimer = Callback::new(move |_| {
        impression.lancer(async move {
            let c = session::client().coupons_attentes(id).await?;
            let n = c.len();
            coupons.set(Some(c));
            Ok(format!("{n} coupon(s) prêts à imprimer."))
        });
    });
    view! {
        {move || match suivi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement du suivi…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| suivi.refetch())/>
            }.into_any(),
            Some(Ok(s)) => view! { <Tableau id=id s=s ecriture=ecriture filtre=filtre recharger=Callback::new(move |_| suivi.refetch())/> }.into_any(),
        }}
        <p><a href=ent_web_api::lien_export_attentes(id) download="">"Exporter « à jour / pas à jour » par classe"</a></p>
        <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=impression.en_cours on_click=imprimer>
            "Préparer les coupons papier"
        </Bouton>
        <RetourEcriture ecriture=impression/>
        {move || coupons.get().map(|l| view! { <Coupons liste=l/> })}
    }
}

#[component]
fn Tableau(
    id: Uuid,
    s: SuiviAttentesDto,
    ecriture: Ecriture,
    filtre: RwSignal<String>,
    recharger: Callback<()>,
) -> impl IntoView {
    let nouvelle = RwSignal::new(String::new());
    let lignes = StoredValue::new(s.lignes.clone());
    let attentes = StoredValue::new(s.attentes.clone());
    view! {
        <section aria-label="Suivi des réponses">
            <ul>
                {s.attentes.iter().map(|a| {
                    let aid = a.id;
                    view! {
                        <li>
                            {format!("{} (avant le {})", a.libelle, a.echeance.format("%d/%m/%Y"))}
                            {a.close.then(|| view! { <Badge libelle="Close" ton=TonEtat::Neutre/> })}
                            <Bouton
                                variante=Variante::Secondaire
                                taille=Taille::Compacte
                                en_cours=ecriture.en_cours
                                libelle_accessible=format!("Prolonger « {} » à la date saisie", a.libelle)
                                on_click=Callback::new(move |_| {
                                    let Ok(d) = NaiveDate::parse_from_str(&nouvelle.get_untracked(), "%Y-%m-%d") else {
                                        ecriture.manque("Indiquez la date.");
                                        return;
                                    };
                                    ecriture.lancer(async move {
                                        session::client().prolonger_attente(id, aid, d).await?;
                                        recharger.run(());
                                        Ok("Échéance prolongée.".to_string())
                                    });
                                })
                            >
                                "Prolonger"
                            </Bouton>
                            <Bouton
                                variante=Variante::Secondaire
                                taille=Taille::Compacte
                                en_cours=ecriture.en_cours
                                libelle_accessible=format!("Clore « {} »", a.libelle)
                                on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().cloturer_attente(id, aid).await?;
                                        recharger.run(());
                                        Ok("Attente close : plus de relance.".to_string())
                                    });
                                })
                            >
                                "Clore"
                            </Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
            <ChampTexte id=format!("att-prolonger-{id}") libelle="Nouvelle échéance (pour prolonger)" valeur=nouvelle genre="date"/>
            <table class="ui-tableau">
                <caption class="texte-attenue">"Par classe"</caption>
                <thead>
                    <tr><th scope="col">"Classe"</th><th scope="col">"À jour"</th><th scope="col">"En partie"</th><th scope="col">"Rien fait"</th></tr>
                </thead>
                <tbody>
                    {s.classes.iter().map(|c| view! {
                        <tr><th scope="row">{c.classe.clone()}</th><td>{c.a_jour}</td><td>{c.en_partie}</td><td>{c.rien}</td></tr>
                    }).collect_view()}
                </tbody>
            </table>
            <Selection id=format!("att-filtre-{id}") libelle="Afficher" valeur=filtre options=vec![
                (String::new(), "Tous les élèves".to_string()),
                ("rien".to_string(), "Rien fait".to_string()),
                ("en_partie".to_string(), "En partie".to_string()),
                ("a_jour".to_string(), "À jour".to_string()),
            ]/>
            <ul>
                {move || {
                    let f = filtre.get();
                    lignes.get_value().into_iter()
                        .filter(|l| f.is_empty() || l.synthese == f)
                        .map(|l| {
                            let classe = l.classe.clone().map(|c| format!(" ({c})")).unwrap_or_default();
                            let eleve = l.eleve_id;
                            let details = attentes.get_value().into_iter().zip(l.etats.clone()).map(|(a, e)| {
                                let papier = a.type_attente == "prise_connaissance" && e != "fait" && !a.close;
                                let aid = a.id;
                                view! {
                                    <span class="texte-attenue">{format!(" · {} : {}", a.libelle, libelle_etat(&e))}</span>
                                    {papier.then(|| view! {
                                        <Bouton
                                            variante=Variante::Secondaire
                                            taille=Taille::Compacte
                                            en_cours=ecriture.en_cours
                                            on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().saisir_coupon(id, aid, eleve).await?;
                                                    recharger.run(());
                                                    Ok("Coupon papier enregistré.".to_string())
                                                });
                                            })
                                        >
                                            "Coupon rendu"
                                        </Bouton>
                                    })}
                                }
                            }).collect_view();
                            view! {
                                <li>
                                    <strong>{format!("{} {}{classe}", l.prenom, l.nom)}</strong>
                                    {format!(" — {}", libelle_synthese(&l.synthese))}
                                    {details}
                                </li>
                            }
                        }).collect_view()
                }}
            </ul>
        </section>
    }
}

#[component]
fn Coupons(liste: Vec<CouponDto>) -> impl IntoView {
    view! {
        <Bouton
            variante=Variante::Secondaire
            taille=Taille::Compacte
            on_click=Callback::new(|_| {
                #[cfg(feature = "hydrate")]
                if let Some(w) = web_sys::window() {
                    let _ = w.print();
                }
            })
        >
            "Imprimer"
        </Bouton>
        <div class="impression">
            {liste.into_iter().map(|c| view! {
                <article class="coupon">
                    <h3 class="vs-section-titre">{c.titre}</h3>
                    <p>{format!("{} {} {}", c.prenom, c.nom, c.classe.unwrap_or_default())}</p>
                    <ul>
                        {c.attentes.into_iter().map(|a| view! {
                            <li>{format!("☐ {} (avant le {})", a.libelle, a.echeance.format("%d/%m/%Y"))}</li>
                        }).collect_view()}
                    </ul>
                    <p>"Date et signature :"</p>
                    <p class="texte-attenue">{format!("Code : {}", c.code)}</p>
                </article>
            }).collect_view()}
        </div>
    }
}

/// « À faire » du fil « Informations » : ce que les campagnes attendent encore, enfant par enfant.
#[component]
pub fn SectionMesAttentes() -> impl IntoView {
    let attentes = LocalResource::new(|| async { session::client().mes_attentes().await });
    view! {
        {move || match attentes.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="ra-section" aria-label="Réponses attendues">
                    <h2 class="vs-section-titre">"Réponses attendues"</h2>
                    <ul class="jvs-liste">
                        {l.into_iter().map(|a| view! {
                            <li class="jvs-ligne">
                                <strong>{a.libelle.clone()}</strong>
                                <span class="texte-attenue">
                                    {format!(" — {}, {}, avant le {}", a.eleve_prenom, a.titre, a.echeance.format("%d/%m/%Y"))}
                                </span>
                                <Badge
                                    libelle=libelle_etat(&a.etat)
                                    ton=if a.etat == "fait" { TonEtat::Ok } else { TonEtat::Avertissement }
                                />
                                {(!a.lien.is_empty() && a.etat != "fait").then(|| view! {
                                    <a href=a.lien.clone()>"Répondre"</a>
                                })}
                            </li>
                        }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composition_d_une_attente() {
        assert!(composer_attente("paiement", "Participation", "2026-03-01", "", true).is_err());
        let a = composer_attente(
            "document",
            "Attestation",
            "2026-03-01",
            "assurance_scolaire",
            true,
        )
        .expect("attente");
        assert_eq!(a.type_piece.as_deref(), Some("assurance_scolaire"));
        assert_eq!(libelle_etat("non_facture"), "Pas encore facturé");
    }
}
