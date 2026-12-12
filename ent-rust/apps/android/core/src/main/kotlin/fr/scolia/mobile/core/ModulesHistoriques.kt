package fr.scolia.mobile.core

import fr.scolia.mobile.core.Profil.ELEVE
import fr.scolia.mobile.core.Profil.FAMILLE
import fr.scolia.mobile.core.Profil.PERSONNEL

/**
 * Règles de visibilité des modules d'origine (avant le registre). Les nouveaux modules ne s'ajoutent **pas** ici :
 * ils déclarent leur propre fichier. Chaque règle reprend à l'identique l'ancien calcul de `Capacites.espacePour`
 * (`CapacitesCaracterisationTest` le prouve sur 4 096 jeux de droits par profil).
 */
object ModulesHistoriques {
    private fun famille(c: ContexteModule) = c.profil == ELEVE || c.profil == FAMILLE
    private fun personnel(c: ContexteModule, regle: (ContexteModule) -> Boolean) = c.profil == PERSONNEL && regle(c)

    val declarations: List<DeclarationModule> = listOf(
        declarer(Module.ACCUEIL, 0) { true },
        declarer(Module.APPEL, 1) { c ->
            // Porté par les cours du professeur (mes classes / groupes) ou par la déclaration d'absences ; créneaux filtrés côté serveur.
            personnel(c) { (it.a("absences.lire") && it.enseigne) || it.a("absences.declarer") }
        },
        declarer(Module.VIE_SCOLAIRE, 2) { c ->
            personnel(c) {
                it.aEtablissement("absences.lire") || it.a("appel.verifier") || it.a("absences.justifier") || it.a("assiduite.signaler")
            }
        },
        declarer(Module.ABSENCES, 3) { it.profil == FAMILLE },
        declarer(Module.NOTES, 5) { famille(it) },
        // Saisie sur la grille d'évaluation `/eva/*` ; l'ancienne route `POST /eleves/{id}/notes` reste fermée (410, V0 D1).
        declarer(Module.SAISIE_NOTES, 8) { c -> personnel(c) { it.a("notes.saisir") } },
        declarer(Module.AGENDA, 7) { c -> famille(c) || personnel(c) { it.enseigne } },
        declarer(Module.EDT, 6) { true },
        declarer(Module.MESSAGERIE, 4) { true },
        declarer(Module.FORMULAIRES) { famille(it) },
        declarer(Module.AUTORISATIONS) { it.profil == FAMILLE },
        // Registre des violations (socle 27) : tout personnel déclare en trente secondes ; le registre reste sur le web.
        declarer(Module.SIGNALER, 9) { c -> personnel(c) { it.a("violations.declarer") } },
        // Matériel (socle 44, M6) : tout le personnel signale une panne ; prêts, inventaire et suivi restent sur le web.
        declarer(Module.MATERIEL, 10) { c -> personnel(c) { it.aEtablissement("agenda.lieux.lire") } },
        // Inclusion (IN10a) : aucun droit n'est émis pour l'AESH (le serveur juge sur l'affectation en cours) ; « Mes élèves »
        // est proposé au personnel qui n'a ni appel, ni vie scolaire, ni saisie de notes.
        declarer(Module.AESH) { c ->
            personnel(c) { Module.APPEL !in it.dejaVisibles && Module.VIE_SCOLAIRE !in it.dejaVisibles && !it.a("notes.saisir") }
        },
        declarer(Module.MES_AMENAGEMENTS) { famille(it) },
        // Inclusion (IN10b) : le serveur juge élève par élève (portée) ; l'ouverture d'un élève vaut accusé de lecture.
        declarer(Module.ELEVES_AMENAGES) { c -> personnel(c) { it.a(InclusionIn10b.ACTION_LISTE_PROFESSEUR) } },
        declarer(Module.MES_CONVOCATIONS) { famille(it) },
        // Fiche élève allégée (socle 2, E10) : l'annuaire des élèves, portée jugée par le serveur.
        declarer(Module.ELEVES) { c -> personnel(c) { it.a("eleves.annuaire") } },
        // Structure (socle 5) : « mes cours et mes groupes » en lecture ; aucune gestion de structure sur mobile (D-003).
        declarer(Module.MES_CLASSES) { c -> personnel(c) { it.enseigne } },
        declarer(Module.PROFIL) { true },
    )
}
