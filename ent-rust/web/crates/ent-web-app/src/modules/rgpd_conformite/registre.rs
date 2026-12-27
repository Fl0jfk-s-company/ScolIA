//! `/web/rgpd/registre` : le registre des traitements. Chaque fiche arrive remplie ; l'établissement garde le texte ou le
//! modifie, puis valide l'ensemble.

use ent_web_api::rgpd_conformite_types::{
    AnnonceSousTraitantDto, DestinataireBody, DestinataireRetraitBody, FicheRegistreDto,
    ObjectionBody, RegistreDto, SousTraitantLocalDto, SousTraitantRetraitBody, SousTraitantsDto,
    TraitementLocalBody, TraitementLocalDto,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, Niveau, Selection, Squelette, Taille,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{
    avancement, corps_fiche, etat_fiche, libelle, libelle_ecart, motif_exige, non_vide, options,
    phrase_changement, phrase_duree_fiche, SaisieFiche, BASES, RESPONSABLES,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageRegistreTraitements() -> impl IntoView {
    let registre = LocalResource::new(|| async { session::client().registre_traitements().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| registre.refetch()));
    view! {
        <Title text="Registre des traitements"/>
        <EnTetePage
            surtitre="Protection des données".to_string()
            titre="Registre des traitements".to_string()
            sous_titre="Ce que l'établissement fait des données, et pourquoi. ScolIA remplit les fiches et signale ce qui change.".to_string()
        >
            <a class="ui-btn ui-btn--secondaire" href="/web/api/rgpd/registre/registre.pdf"
                download="registre-traitements.pdf">"Registre en PDF"</a>
        </EnTetePage>
        <p><a href="/web/rgpd">"Retour à la protection des données"</a></p>
        <div class="rgpd-retour"><RetourEcriture ecriture=ecriture/></div>
        {move || match registre.get() {
            None => view! { <Squelette lignes=8 libelle="Chargement du registre…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| registre.refetch())/>
            }.into_any(),
            Some(Ok(r)) => view! { <Registre r=r ecriture=ecriture/> }.into_any(),
        }}
        <SectionSousTraitants/>
        <Historique ecriture=ecriture/>
    }
}

/// Qui a changé quoi dans le registre, avec l'ancien texte et le nouveau. Chargé à l'ouverture seulement.
#[component]
fn Historique(ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let lignes = LocalResource::new(move || {
        let lire = ouvert.get();
        ecriture.annonce.track();
        async move {
            match lire {
                true => session::client().registre_historique().await.map(Some),
                false => Ok(None),
            }
        }
    });
    view! {
        <details class="rgpd-carte" on:toggle=move |_| ouvert.set(true)>
            <summary>"Dernières modifications du registre"</summary>
            {move || match lignes.get() {
                None | Some(Ok(None)) => view! { <Squelette lignes=3 libelle="Chargement de l'historique…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lignes.refetch())/>
                }.into_any(),
                Some(Ok(Some(l))) if l.is_empty() => view! { <p class="texte-attenue">"Aucune modification pour le moment."</p> }.into_any(),
                Some(Ok(Some(l))) => view! {
                    <ul>
                        {l.into_iter().map(|c| view! {
                            <li>{format!("{}, {} : {}.", date_heure_paris(c.le),
                                c.par.clone().unwrap_or_else(|| "compte supprimé".into()), phrase_changement(&c))}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </details>
    }
}

#[component]
fn Registre(r: RegistreDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let gerer = moteur.with(|m| m.a_etablissement("conformite.gerer"));
    let valider = moteur.with(|m| m.a_etablissement("conformite.valider"));
    let a = avancement(&r);
    let niveau = if a.a_revoir + a.proposees + a.locaux_a_completer > 0 {
        Niveau::Avertissement
    } else {
        Niveau::Info
    };
    let garder = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client()
                .registre_garder_propositions()
                .await
                .map(|_| "Propositions gardées.".to_string())
        })
    });
    let tout_valider = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client()
                .registre_valider()
                .await
                .map(|_| "Registre validé.".to_string())
        })
    });
    let (actives, eteintes): (Vec<_>, Vec<_>) = r.fiches.into_iter().partition(|f| f.actif);
    view! {
        <Alerte niveau=niveau titre=a.phrase()/>
        <div class="rgpd-carte__actions">
            {(gerer && a.proposees > 0).then(|| view! {
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=garder>
                    "Garder les textes proposés"
                </Bouton>
            })}
            {(valider && a.validable()).then(|| view! {
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=tout_valider>
                    "Valider le registre"
                </Bouton>
            })}
        </div>
        <section class="classe-section" aria-labelledby="reg-fiches">
            <h2 id="reg-fiches">"Traitements dans ScolIA"</h2>
            {actives.into_iter().map(|f| view! { <Fiche f=f ecriture=ecriture gerer=gerer/> }).collect_view()}
            {(!eteintes.is_empty()).then(|| {
                let noms = eteintes.iter().map(|f| f.libelle.as_str()).collect::<Vec<_>>().join(" ; ");
                view! { <p class="texte-attenue">{format!("Modules éteints, sans fiche à remplir : {noms}.")}</p> }
            })}
        </section>
        <section class="classe-section" aria-labelledby="reg-locaux">
            <h2 id="reg-locaux">"Traitements hors ScolIA"</h2>
            <p>"Un autre logiciel, un cahier papier, des caméras : le registre doit aussi les citer."</p>
            {r.traitements_hors_scolia.into_iter().map(|t| view! {
                <FicheLocale t=t ecriture=ecriture gerer=gerer/>
            }).collect_view()}
            {gerer.then(|| view! { <AjoutLocal ecriture=ecriture/> })}
        </section>
    }
}

fn liste(l: &[String]) -> String {
    if l.is_empty() {
        "Aucun".into()
    } else {
        l.join(", ")
    }
}

#[component]
fn Fiche(f: FicheRegistreDto, ecriture: Ecriture, gerer: bool) -> impl IntoView {
    let (etat, ton) = etat_fiche(&f.etat);
    let ecarts = f
        .ecarts_ouverts
        .iter()
        .map(|e| libelle_ecart(e))
        .collect::<Vec<_>>()
        .join(", ");
    let saisie = SaisieFiche {
        finalite: f.finalite.clone(),
        base_legale: f.base_legale.clone(),
        motif: f.base_legale_motif.clone().unwrap_or_default(),
        responsable: f.responsable.clone(),
        responsable_libelle: f.responsable_libelle.clone().unwrap_or_default(),
    };
    let validation = f.valide_le.map(|d| {
        format!(
            "Version {} validée le {}.",
            f.version_validee.unwrap_or(1),
            date_heure_paris(d)
        )
    });
    let soustraitants = liste(&f.soustraitants);
    let destinataires = liste(&f.destinataires_internes);
    view! {
        <details class="rgpd-carte" open=f.etat == "a_revoir">
            <summary>{f.libelle.clone()}" "<Badge libelle=etat ton=ton/></summary>
            {(!ecarts.is_empty()).then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre=format!("Depuis la validation, {ecarts}.")/>
            })}
            {validation.map(|v| view! { <p class="texte-attenue">{v}</p> })}
            <dl class="rgpd-definitions">
                <dt>"Personnes"</dt><dd>{liste(&f.personnes)}</dd>
                <dt>"Données"</dt><dd>{liste(&f.categories_donnees)}</dd>
                <dt>"Qui les lit"</dt><dd>{destinataires}</dd>
                <dt>"Sous-traitants"</dt><dd>{soustraitants}</dd>
                <dt>"Durées"</dt>
                <dd>
                    <ul>
                        {f.durees.iter().map(|d| view! {
                            <li>{phrase_duree_fiche(d)}</li>
                        }).collect_view()}
                    </ul>
                    <a href="/web/rgpd/durees">"Modifier les durées"</a>
                </dd>
            </dl>
            <Destinataires code=f.code.clone() externes=f.destinataires_externes.clone() ecriture=ecriture gerer=gerer/>
            <FormulaireFiche code=f.code saisie=saisie base_proposee=f.base_legale_proposee
                finalite_proposee=f.finalite_proposee ecriture=ecriture gerer=gerer/>
        </details>
    }
}

#[component]
fn FicheLocale(t: TraitementLocalDto, ecriture: Ecriture, gerer: bool) -> impl IntoView {
    let (etat, ton) = etat_fiche(&t.etat);
    let code = StoredValue::new(t.code.clone());
    let saisie = SaisieFiche {
        finalite: t.finalite,
        base_legale: t.base_legale,
        motif: t.base_legale_motif.unwrap_or_default(),
        responsable: t.responsable,
        responsable_libelle: t.responsable_libelle.unwrap_or_default(),
    };
    let retirable = gerer && t.etat != "valide";
    view! {
        <details class="rgpd-carte">
            <summary>{t.libelle}" "<Badge libelle=etat ton=ton/></summary>
            <FormulaireFiche code=t.code saisie=saisie base_proposee="mission_interet_public".to_string()
                finalite_proposee=None ecriture=ecriture gerer=gerer/>
            {retirable.then(|| view! {
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client()
                            .registre_retirer_local(&code.get_value())
                            .await
                            .map(|_| "Traitement retiré.".to_string())
                    }))>
                    "Retirer ce traitement"
                </Bouton>
            })}
        </details>
    }
}

#[component]
fn FormulaireFiche(
    code: String,
    saisie: SaisieFiche,
    base_proposee: String,
    finalite_proposee: Option<String>,
    ecriture: Ecriture,
    gerer: bool,
) -> impl IntoView {
    let finalite = RwSignal::new(saisie.finalite);
    let base = RwSignal::new(saisie.base_legale);
    let motif = RwSignal::new(saisie.motif);
    let responsable = RwSignal::new(saisie.responsable);
    let nom = RwSignal::new(saisie.responsable_libelle);
    let fige = Signal::stored(!gerer);
    let id = StoredValue::new(code);
    let proposee = StoredValue::new(base_proposee);
    let propose = StoredValue::new(finalite_proposee);
    let aide = format!(
        "ScolIA propose : {}.",
        libelle(BASES, &proposee.get_value()).to_lowercase()
    );
    let enregistrer = move || {
        let s = SaisieFiche {
            finalite: finalite.get_untracked(),
            base_legale: base.get_untracked(),
            motif: motif.get_untracked(),
            responsable: responsable.get_untracked(),
            responsable_libelle: nom.get_untracked(),
        };
        match corps_fiche(&s, &proposee.get_value()) {
            Err(m) => ecriture.erreur.set(Some(m.into())),
            Ok(b) => ecriture.lancer(async move {
                session::client()
                    .registre_enregistrer_fiche(&id.get_value(), &b)
                    .await
                    .map(|_| "Fiche enregistrée.".to_string())
            }),
        }
    };
    let champ = move |nom: &str| format!("reg-{}-{nom}", id.get_value());
    view! {
        <form class="rgpd-formulaire" on:submit=move |ev| { ev.prevent_default(); enregistrer(); }>
            <ZoneTexte id=champ("finalite") libelle="À quoi sert ce traitement" valeur=finalite requis=true desactive=fige/>
            {(gerer && propose.with_value(Option::is_some)).then(|| view! {
                <Bouton variante=Variante::Discret taille=Taille::Compacte
                    on_click=Callback::new(move |_| finalite.set(propose.get_value().unwrap_or_default()))>
                    "Reprendre le texte proposé"
                </Bouton>
            })}
            <Selection id=champ("base") libelle="Base légale" valeur=base options=options(BASES) aide=aide desactive=fige/>
            {move || motif_exige(&base.get(), &proposee.get_value()).then(|| view! {
                <ZoneTexte id=champ("motif") libelle="Pourquoi cette base légale" valeur=motif requis=true desactive=fige/>
            })}
            <Selection id=champ("responsable") libelle="Responsable du traitement" valeur=responsable
                options=options(RESPONSABLES) desactive=fige/>
            {move || (responsable.get() != "etablissement").then(|| view! {
                <ChampTexte id=champ("nom") libelle="Nom du responsable" valeur=nom requis=true desactive=fige/>
            })}
            {gerer.then(|| view! {
                <div class="rgpd-carte__actions">
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer cette fiche"</Bouton>
                </div>
            })}
        </form>
    }
}

/// Le serveur rend « Rectorat (administration) » : le retrait se fait sur le nom seul.
fn nom_destinataire(affiche: &str) -> String {
    ["administration", "partenaire"]
        .iter()
        .find_map(|n| affiche.strip_suffix(&format!(" ({n})")))
        .unwrap_or(affiche)
        .to_string()
}

#[component]
fn Destinataires(
    code: String,
    externes: Vec<String>,
    ecriture: Ecriture,
    gerer: bool,
) -> impl IntoView {
    let id = StoredValue::new(code);
    let nom = RwSignal::new(String::new());
    let nature = RwSignal::new("administration".to_string());
    let ajouter = move || {
        let Some(libelle) = non_vide(&nom.get_untracked()) else {
            ecriture
                .erreur
                .set(Some("Donnez le nom du destinataire.".into()));
            return;
        };
        let b = DestinataireBody {
            libelle,
            nature: nature.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client()
                .registre_ajouter_destinataire(&id.get_value(), &b)
                .await
                .map(|_| "Destinataire ajouté.".to_string())
        });
    };
    let vide = externes.is_empty();
    let natures = options(&[
        ("administration", "Administration"),
        ("partenaire", "Partenaire"),
    ]);
    view! {
        <h3>"Destinataires extérieurs"</h3>
        {vide.then(|| view! { <p class="texte-attenue">"Aucun."</p> })}
        <ul class="ui-liste">
            {externes.into_iter().map(|e| {
                let retire = StoredValue::new(nom_destinataire(&e));
                let accessible = format!("Retirer {e}");
                view! {
                    <li class="ui-liste__element">
                        <span class="ui-liste__principal">{e}</span>
                        {gerer.then(|| view! {
                            <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours
                                libelle_accessible=accessible
                                on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    let b = DestinataireRetraitBody { libelle: retire.get_value() };
                                    session::client()
                                        .registre_retirer_destinataire(&id.get_value(), &b)
                                        .await
                                        .map(|_| "Destinataire retiré.".to_string())
                                }))>
                                "Retirer"
                            </Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
        {gerer.then(|| view! {
            <form class="rgpd-ligne" on:submit=move |ev| { ev.prevent_default(); ajouter(); }>
                <ChampTexte id=format!("reg-{}-destinataire", id.get_value()) libelle="Ajouter un destinataire" valeur=nom
                    placeholder="Rectorat, transporteur…"/>
                <Selection id=format!("reg-{}-nature", id.get_value()) libelle="Nature" valeur=nature options=natures/>
                <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>"Ajouter"</Bouton>
            </form>
        })}
    }
}

#[component]
fn AjoutLocal(ecriture: Ecriture) -> impl IntoView {
    let nom = RwSignal::new(String::new());
    let finalite = RwSignal::new(String::new());
    let ajouter = move || {
        let (Some(libelle), Some(finalite_saisie)) = (
            non_vide(&nom.get_untracked()),
            non_vide(&finalite.get_untracked()),
        ) else {
            ecriture
                .erreur
                .set(Some("Donnez un nom et dites à quoi il sert.".into()));
            return;
        };
        let b = TraitementLocalBody {
            libelle,
            finalite: finalite_saisie,
        };
        ecriture.lancer(async move {
            session::client()
                .registre_ajouter_local(&b)
                .await
                .map(|_| "Traitement ajouté.".to_string())
        });
    };
    view! {
        <form class="rgpd-carte" on:submit=move |ev| { ev.prevent_default(); ajouter(); }>
            <h3>"Ajouter un traitement"</h3>
            <ChampTexte id="reg-local-nom" libelle="Nom" valeur=nom requis=true placeholder="Vidéosurveillance du portail"/>
            <ZoneTexte id="reg-local-finalite" libelle="À quoi il sert" valeur=finalite requis=true/>
            <div class="rgpd-carte__actions">
                <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>"Ajouter"</Bouton>
            </div>
        </form>
    }
}

// ───────────────────────────── Sous-traitants ─────────────────────────────

#[component]
fn SectionSousTraitants() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().sous_traitants().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <section class="classe-section" aria-labelledby="reg-soustraitants">
            <h2 id="reg-soustraitants">"Sous-traitants"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des sous-traitants…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(s)) => view! { <SousTraitants s=s ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn SousTraitants(s: SousTraitantsDto, ecriture: Ecriture) -> impl IntoView {
    let gerer = use_droits_moteur().with(|m| m.a_etablissement("soustraitants.gerer"));
    let sans_plateforme = s.plateforme.is_empty();
    let sans_local = s.locaux.is_empty();
    view! {
        <h3>"Choisis par ScolIA"</h3>
        {sans_plateforme.then(|| view! {
            <p class="texte-attenue">"La liste n'est pas encore renseignée par ScolIA."</p>
        })}
        <ul class="ui-liste">
            {s.plateforme.into_iter().map(|p| view! {
                <li class="ui-liste__element">
                    <div class="ui-liste__principal">
                        <span class="ui-liste__titre">{p.nom}</span>
                        <span class="ui-liste__detail">{format!("{}, {}", p.service, p.pays)}</span>
                    </div>
                </li>
            }).collect_view()}
        </ul>
        {s.annonces.into_iter().map(|a| view! { <Annonce a=a ecriture=ecriture gerer=gerer/> }).collect_view()}
        <h3>"Choisis par l'établissement"</h3>
        {sans_local.then(|| view! { <p class="texte-attenue">"Aucun."</p> })}
        <ul class="ui-liste">
            {s.locaux.into_iter().map(|l| view! { <SousTraitantLocal l=l ecriture=ecriture gerer=gerer/> }).collect_view()}
        </ul>
        {gerer.then(|| view! { <AjoutSousTraitant ecriture=ecriture/> })}
    }
}

#[component]
fn Annonce(a: AnnonceSousTraitantDto, ecriture: Ecriture, gerer: bool) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let quoi = match a.nature.as_str() {
        "entree" => "arrive",
        "sortie" => "part",
        _ => "change",
    };
    let titre = format!(
        "{} {quoi} le {}",
        a.soustraitant,
        a.effet_le.format("%d/%m/%Y")
    );
    let id = a.id;
    let objecter = move || {
        let Some(m) = non_vide(&motif.get_untracked()) else {
            ecriture
                .erreur
                .set(Some("Expliquez votre objection.".into()));
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .sous_traitants_objecter(id, &ObjectionBody { motif: m })
                .await
                .map(|_| "Objection enregistrée.".to_string())
        });
    };
    let ouverte = gerer && a.objection_possible && !a.objection_deposee;
    view! {
        <Alerte niveau=Niveau::Info titre=titre>
            {a.objection_deposee.then(|| view! { <p>"Votre objection est enregistrée."</p> })}
            {ouverte.then(|| view! {
                <form class="rgpd-ligne" on:submit=move |ev| { ev.prevent_default(); objecter(); }>
                    <ChampTexte id=format!("reg-objection-{id}") libelle="Vous vous y opposez ? Dites pourquoi" valeur=motif/>
                    <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>"S'opposer"</Bouton>
                </form>
            })}
        </Alerte>
    }
}

#[component]
fn SousTraitantLocal(l: SousTraitantLocalDto, ecriture: Ecriture, gerer: bool) -> impl IntoView {
    let accessible = format!("Retirer {}", l.nom);
    let detail = if l.accord_connu {
        format!("{} · accord de traitement signé", l.service)
    } else {
        format!("{} · accord de traitement à obtenir", l.service)
    };
    let b = StoredValue::new(SousTraitantRetraitBody {
        nom: l.nom.clone(),
        service: l.service,
    });
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{l.nom}</span>
                <span class="ui-liste__detail">{detail}</span>
            </div>
            {gerer.then(|| view! {
                <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours
                    libelle_accessible=accessible
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client()
                            .sous_traitants_retirer(&b.get_value())
                            .await
                            .map(|_| "Sous-traitant retiré.".to_string())
                    }))>
                    "Retirer"
                </Bouton>
            })}
        </li>
    }
}

#[component]
fn AjoutSousTraitant(ecriture: Ecriture) -> impl IntoView {
    let nom = RwSignal::new(String::new());
    let service = RwSignal::new(String::new());
    let accord = RwSignal::new(false);
    let ajouter = move || {
        let (Some(n), Some(s)) = (
            non_vide(&nom.get_untracked()),
            non_vide(&service.get_untracked()),
        ) else {
            ecriture
                .erreur
                .set(Some("Donnez un nom et le service rendu.".into()));
            return;
        };
        let b = SousTraitantLocalDto {
            nom: n,
            service: s,
            region: None,
            accord_connu: accord.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client()
                .sous_traitants_ajouter(&b)
                .await
                .map(|_| "Sous-traitant ajouté.".to_string())
        });
    };
    view! {
        <form class="rgpd-carte" on:submit=move |ev| { ev.prevent_default(); ajouter(); }>
            <h3>"Ajouter un prestataire"</h3>
            <ChampTexte id="reg-st-nom" libelle="Nom" valeur=nom requis=true/>
            <ChampTexte id="reg-st-service" libelle="Service rendu" valeur=service requis=true placeholder="Photos de classe"/>
            <Case id="reg-st-accord" libelle="Un accord de traitement des données est signé" coche=accord/>
            <div class="rgpd-carte__actions">
                <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>"Ajouter"</Bouton>
            </div>
        </form>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_retrait_vise_le_nom_sans_sa_nature() {
        assert_eq!(nom_destinataire("Rectorat (administration)"), "Rectorat");
        assert_eq!(
            nom_destinataire("Mairie (service jeunesse) (partenaire)"),
            "Mairie (service jeunesse)"
        );
        assert_eq!(liste(&[]), "Aucun");
    }
}
