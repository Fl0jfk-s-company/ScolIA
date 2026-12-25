//! Répartition dans les classes : `/web/repartition`. Avis du professeur principal, souhaits des familles, proposition
//! calculée, ajustements puis publication. Le serveur juge chaque droit et ne transmet à chacun que ce qui le concerne.

use ent_types::repartition::*;
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageRepartition() -> impl IntoView {
    let ecran = LocalResource::new(|| async { session::client().repartitions().await });
    let recharger = Callback::new(move |_| ecran.refetch());
    view! {
        <Title text="Répartition des classes"/>
        <EnTetePage
            surtitre="Préparer la rentrée".to_string()
            titre="Répartition des classes".to_string()
            sous_titre="Composer les classes de l'an prochain.".to_string()
        />
        {move || match ecran.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement des campagnes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(e)) => view! { <Corps ecran=e recharger=recharger/> }.into_any(),
        }}
    }
}

#[component]
fn Corps(ecran: EcranRepDto, recharger: Callback<()>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| recharger.run(())));
    let admin = ecran.administre;
    let famille = ecran.famille;
    let classes = StoredValue::new(ecran.classes);
    let vide = ecran.campagnes.is_empty();
    view! {
        <RetourEcriture ecriture=ecriture/>
        {vide.then(|| view! { <EtatVide titre="Aucune campagne" message="Rien n'est à renseigner pour le moment."/> })}
        {ecran.campagnes.into_iter().map(|c| view! {
            <Campagne c=c admin=admin famille=famille classes=classes ecriture=ecriture/>
        }).collect_view()}
        {admin.then(|| view! {
            <section class="ra-section" aria-labelledby="rep-nouvelle">
                <h2 id="rep-nouvelle" class="vs-section-titre">"Nouvelle campagne"</h2>
                <p class="texte-attenue">"Une campagne par passage, par exemple des 6e vers les 5e."</p>
                <Reglages c=None classes=classes ecriture=ecriture/>
            </section>
        })}
    }
}

#[component]
fn Reglages(
    c: Option<CampagneRepDto>,
    classes: StoredValue<Vec<ChoixClasseDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = c.as_ref().map(|c| c.id);
    let cle = id
        .map(|i| i.simple().to_string())
        .unwrap_or_else(|| "nouvelle".into());
    let libelle = RwSignal::new(c.as_ref().map(|c| c.libelle.clone()).unwrap_or_default());
    let etat = RwSignal::new(
        c.as_ref()
            .map(|c| c.etat.clone())
            .unwrap_or_else(|| "preparation".into()),
    );
    let familles = RwSignal::new(c.as_ref().is_some_and(|c| c.ouverte_familles));
    let capacite = RwSignal::new(
        c.as_ref()
            .and_then(|c| c.arrivees.first())
            .map(|a| a.capacite)
            .unwrap_or(30)
            .to_string(),
    );
    let cases = |origine: bool| -> Vec<(Uuid, String, RwSignal<bool>)> {
        classes.with_value(|l| {
            l.iter()
                .map(|x| {
                    let deja = c.as_ref().is_some_and(|c| {
                        let l = if origine { &c.origines } else { &c.arrivees };
                        l.iter().any(|y| y.classe_id == x.classe_id)
                    });
                    (
                        x.classe_id,
                        format!("{} ({})", x.code, x.annee),
                        RwSignal::new(deja),
                    )
                })
                .collect()
        })
    };
    let (origines, arrivees) = (cases(true), cases(false));
    let choisies = |l: &[(Uuid, String, RwSignal<bool>)]| {
        StoredValue::new(l.iter().map(|x| (x.0, x.2)).collect::<Vec<_>>())
    };
    let (o, a) = (choisies(&origines), choisies(&arrivees));
    let lire = |l: StoredValue<Vec<(Uuid, RwSignal<bool>)>>| {
        l.with_value(|l| {
            l.iter()
                .filter(|x| x.1.get_untracked())
                .map(|x| x.0)
                .collect::<Vec<_>>()
        })
    };
    let enregistrer = Callback::new(move |_| {
        let body = CampagneRepBody {
            libelle: libelle.get_untracked(),
            etat: etat.get_untracked(),
            ouverte_familles: familles.get_untracked(),
            origines: lire(o),
            arrivees: lire(a),
            capacite: capacite.get_untracked().trim().parse().unwrap_or(0),
        };
        ecriture.lancer(async move {
            session::client().rep_campagne(id, &body).await?;
            Ok("Campagne enregistrée.".to_string())
        });
    });
    let etats = vec![
        ("preparation".to_string(), "Préparation".to_string()),
        ("saisie".to_string(), "Saisie ouverte".to_string()),
        ("close".to_string(), "Saisie close".to_string()),
    ];
    let liste = |titre: &'static str, l: Vec<(Uuid, String, RwSignal<bool>)>, pre: String| {
        view! {
            <fieldset>
                <legend>{titre}</legend>
                {l.into_iter().map(|(u, nom, s)| view! { <Case id=format!("{pre}-{}", u.simple()) libelle=nom coche=s/> }).collect_view()}
            </fieldset>
        }
    };
    view! {
        <div class="eva-formulaire">
            <ChampTexte id=format!("rep-t-{cle}") libelle="Titre" valeur=libelle/>
            <Selection id=format!("rep-e-{cle}") libelle="État" valeur=etat options=etats/>
            <ChampTexte id=format!("rep-c-{cle}") libelle="Places par classe d'arrivée" valeur=capacite genre="number"/>
            <Case id=format!("rep-f-{cle}") libelle="Demander leurs souhaits aux familles" coche=familles/>
        </div>
        {liste("Classes actuelles des élèves", origines, format!("rep-o-{cle}"))}
        {liste("Classes à composer", arrivees, format!("rep-a-{cle}"))}
        <p class="eva-actions">
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer la campagne"</Bouton>
        </p>
    }
}

#[component]
fn Campagne(
    c: CampagneRepDto,
    admin: bool,
    famille: bool,
    classes: StoredValue<Vec<ChoixClasseDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = c.id;
    let publiee = c.etat == "publiee";
    let titre_id = format!("rep-{}", id.simple());
    let etat = match c.etat.as_str() {
        "preparation" => "Préparation",
        "saisie" => "Saisie ouverte",
        "close" => "Saisie close",
        "publication" => "Publication à terminer",
        _ => "Publiée",
    };
    let avancement: Vec<String> = c
        .origines
        .iter()
        .map(|o| {
            format!(
                "{} : {}",
                o.code,
                if o.prete { "renseignée" } else { "en attente" }
            )
        })
        .collect();
    let a_signaler: Vec<(Uuid, String)> = c
        .origines
        .iter()
        .filter(|o| c.mes_classes.contains(&o.classe_id) && !o.prete)
        .map(|o| (o.classe_id, o.code.clone()))
        .collect();
    let arrivees = StoredValue::new(c.arrivees.clone());
    let annuaire = StoredValue::new(c.annuaire.clone());
    let reglages = c.clone();
    let calculer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().rep_calculer(id).await?;
            Ok("Proposition calculée.".to_string())
        });
    });
    let confirme = RwSignal::new(false);
    let jour = RwSignal::new(String::new());
    let date_requise = c.date_requise;
    let publier = Callback::new(move |_| {
        let confirmer = confirme.get_untracked();
        let date = jour.get_untracked().parse().ok();
        ecriture.lancer(async move {
            session::client()
                .rep_publier(id, &PublierRepBody { confirmer, date })
                .await?;
            Ok("Classes publiées au registre.".to_string())
        });
    });
    view! {
        <section class="ra-section" aria-labelledby=titre_id.clone()>
            <h2 id=titre_id.clone() class="vs-section-titre">{c.libelle.clone()}</h2>
            <p><Badge libelle=etat.to_string() ton=if publiee { TonEtat::Ok } else { TonEtat::Info }/></p>
            {(admin && c.etat == "publication").then(|| view! {
                <p class="per-refus">"La publication s'est interrompue. Relancez-la, ou repassez la campagne en « Saisie close » dans les réglages pour corriger."</p>
            })}
            {(admin && !avancement.is_empty()).then(|| view! { <p class="texte-attenue">{avancement.join(" · ")}</p> })}
            {(!c.bilan.is_empty()).then(|| view! {
                <ul class="jvs-liste">
                    {c.bilan.iter().map(|b| view! {
                        <li class="jvs-ligne">
                            <strong>{b.code.clone()}</strong>
                            <span>{format!(
                                "{} / {} élèves · {} filles, {} garçons{}",
                                b.effectif, b.capacite, b.filles, b.garcons,
                                b.niveau_moyen.map(|n| format!(" · niveau moyen {n:.1}")).unwrap_or_default()
                            )}</span>
                        </li>
                    }).collect_view()}
                </ul>
            })}
            {(c.masques > 0).then(|| view! { <p class="texte-attenue">{format!("{} élève(s) non affiché(s).", c.masques)}</p> })}
            {c.alertes.iter().map(|a| view! { <p class="per-refus">{a.clone()}</p> }).collect_view()}
            {a_signaler.into_iter().map(|(classe, code)| {
                let prete = Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().rep_prete(id, classe).await?;
                        Ok("Merci, la classe est signalée comme renseignée.".to_string())
                    });
                });
                view! {
                    <p class="eva-actions">
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=prete>{format!("J'ai fini la classe {code}")}</Bouton>
                    </p>
                }
            }).collect_view()}
            {c.eleves.into_iter().map(|e| view! {
                <Eleve e=e campagne=id admin=admin famille=famille publiee=publiee arrivees=arrivees annuaire=annuaire ecriture=ecriture/>
            }).collect_view()}
            {(admin && !publiee).then(|| view! {
                <p class="eva-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=calculer>"Calculer une proposition"</Bouton>
                </p>
                {date_requise.then(|| view! {
                    <div class="eva-formulaire">
                        <ChampTexte id=format!("rep-j-{}", id.simple()) libelle="Jour du changement de classe" valeur=jour genre="date"
                            aide="L'année des classes d'arrivée a commencé : les élèves changeront de classe à ce jour."/>
                    </div>
                })}
                <Case id=format!("rep-ok-{}", id.simple()) libelle="J'ai vérifié : inscrire les élèves dans ces classes au registre" coche=confirme/>
                <p class="eva-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=publier>"Publier la répartition"</Bouton>
                </p>
                <details>
                    <summary>"Réglages de la campagne"</summary>
                    <Reglages c=Some(reglages) classes=classes ecriture=ecriture/>
                </details>
            })}
        </section>
    }
}

/// Trois listes déroulantes de camarades.
fn trois(deja: &[Uuid]) -> [RwSignal<String>; 3] {
    std::array::from_fn(|i| RwSignal::new(deja.get(i).map(|u| u.to_string()).unwrap_or_default()))
}

fn choisis(l: [RwSignal<String>; 3]) -> Vec<Uuid> {
    l.iter()
        .filter_map(|s| s.get_untracked().parse().ok())
        .collect()
}

#[component]
fn Camarades(
    titre: &'static str,
    cle: String,
    valeurs: [RwSignal<String>; 3],
    options: StoredValue<Vec<(String, String)>>,
) -> impl IntoView {
    view! {
        <fieldset>
            <legend>{titre}</legend>
            {valeurs.into_iter().enumerate().map(|(i, v)| view! {
                <Selection id=format!("{cle}-{i}") libelle=format!("Camarade {}", i + 1) valeur=v options=options.get_value()/>
            }).collect_view()}
        </fieldset>
    }
}

#[component]
fn Eleve(
    e: EleveRepDto,
    campagne: Uuid,
    admin: bool,
    famille: bool,
    publiee: bool,
    arrivees: StoredValue<Vec<ClasseRepDto>>,
    annuaire: StoredValue<Vec<CamaradeDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let eleve = e.eleve_id;
    let cle = format!("rep-{}-{}", campagne.simple(), eleve.simple());
    let camarades = StoredValue::new(e.camarades.clone());
    // Les listes ne sont construites qu'à l'ouverture de la fiche.
    let ouvert = RwSignal::new(false);
    let niveau = RwSignal::new(e.niveau.map(|n| n.to_string()).unwrap_or_default());
    let separer = trois(&e.separer);
    let avec = trois(&e.avec);
    let eviter = trois(&e.eviter);
    let classe = RwSignal::new(if e.fige {
        e.classe_id.map(|c| c.to_string()).unwrap_or_default()
    } else {
        String::new()
    });
    let proposee = e.classe_id.and_then(|c| {
        arrivees.with_value(|l| l.iter().find(|x| x.classe_id == c).map(|x| x.code.clone()))
    });
    let avis = Callback::new(move |_| {
        let body = AvisRepBody {
            niveau: niveau.get_untracked().parse().ok(),
            separer: choisis(separer),
        };
        ecriture.lancer(async move {
            session::client().rep_avis(campagne, eleve, &body).await?;
            Ok("Avis enregistré.".to_string())
        });
    });
    let souhaits = Callback::new(move |_| {
        let body = SouhaitsRepBody {
            avec: choisis(avec),
            eviter: choisis(eviter),
        };
        ecriture.lancer(async move {
            session::client()
                .rep_souhaits(campagne, eleve, &body)
                .await?;
            Ok("Souhaits enregistrés.".to_string())
        });
    });
    let souhaits_familles = StoredValue::new(e.souhaits_familles.clone());
    let placer = Callback::new(move |_| {
        let body = PlacerRepBody {
            classe_id: classe.get_untracked().parse().ok(),
        };
        ecriture.lancer(async move {
            session::client().rep_placer(campagne, eleve, &body).await?;
            Ok("Placement enregistré.".to_string())
        });
    });
    let mut choix = vec![(String::new(), "Laisser le calcul décider".to_string())];
    choix.extend(arrivees.with_value(|l| {
        l.iter()
            .map(|c| (c.classe_id.to_string(), c.code.clone()))
            .collect::<Vec<_>>()
    }));
    let choix_classes = StoredValue::new(choix);
    let niveaux = StoredValue::new(vec![
        (String::new(), "Sans avis".to_string()),
        ("1".to_string(), "1 (grandes difficultés)".to_string()),
        ("2".to_string(), "2 (fragile)".to_string()),
        ("3".to_string(), "3 (moyen)".to_string()),
        ("4".to_string(), "4 (bon)".to_string()),
        ("5".to_string(), "5 (très bon)".to_string()),
    ]);
    let resume = format!(
        "{} ({}){}{}",
        e.nom,
        e.classe_origine,
        proposee.map(|c| format!(" → {c}")).unwrap_or_default(),
        if e.fige { " · placé à la main" } else { "" }
    );
    view! {
        <details class="per-carte">
            <summary on:click=move |_| ouvert.set(true)>{resume}</summary>
            {move || ouvert.get().then(|| {
                let mut opts = vec![(String::new(), "Personne".to_string())];
                if admin {
                    opts.extend(annuaire.with_value(|l| l.iter().filter(|c| c.eleve_id != eleve).map(|c| (c.eleve_id.to_string(), c.nom.clone())).collect::<Vec<_>>()));
                } else {
                    opts.extend(camarades.with_value(|l| l.iter().map(|c| (c.eleve_id.to_string(), c.nom.clone())).collect::<Vec<_>>()));
                }
                let options = StoredValue::new(opts);
                view! {
                {(!famille).then(|| view! {
                    <div class="eva-formulaire">
                        <Selection id=format!("{cle}-n") libelle="Niveau scolaire" valeur=niveau options=niveaux.get_value()/>
                    </div>
                    <Camarades titre="À ne pas mettre dans la même classe" cle=format!("{cle}-s") valeurs=separer options=options/>
                    {(!publiee).then(|| view! {
                        <p class="eva-actions">
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=avis>"Enregistrer l'avis"</Bouton>
                        </p>
                    })}
                })}
                {famille.then(|| view! {
                    <Camarades titre="Aimerait être avec" cle=format!("{cle}-a") valeurs=avec options=options/>
                    <Camarades titre="Préférerait ne pas être avec" cle=format!("{cle}-e") valeurs=eviter options=options/>
                    <p class="texte-attenue">"Ces souhaits sont pris en compte autant que possible, sans garantie. Camarade absent de la liste : contactez l'établissement."</p>
                    <p class="eva-actions">
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=souhaits>"Envoyer les souhaits"</Bouton>
                    </p>
                })}
                {souhaits_familles.get_value().iter().map(|s| view! { <p class="texte-attenue">{format!("Souhait de {s}")}</p> }).collect_view()}
                {(admin && !publiee).then(|| view! {
                    <div class="eva-formulaire">
                        <Selection id=format!("{cle}-c") libelle="Imposer une classe" valeur=classe options=choix_classes.get_value()/>
                    </div>
                    <p class="eva-actions">
                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=placer>"Appliquer"</Bouton>
                    </p>
                })}
                }
            })}
        </details>
    }
}
