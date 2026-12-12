package fr.scolia.mobile.core

import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals

/**
 * Filet du refactor « registre de modules » : l'espace calculé pour chaque profil et chaque combinaison de droits
 * (2 puissance 12, soit 4 096 jeux, par profil) doit rester **identique terme à terme** à celui d'avant le refactor.
 * Un module qui deviendrait visible (ou disparaîtrait) pour un profil change l'empreinte et rend ce test rouge.
 * Si un nouveau module est ajouté volontairement, le test dédié du module le couvre ; ce filet ne change pas.
 */
class CapacitesCaracterisationTest {
    private val atomes = listOf(
        Droit("absences.lire", "etablissement"), Droit("absences.lire", "mes_classes"), Droit("absences.lire", "mes_groupes"),
        Droit("absences.declarer", "mes_classes"), Droit("appel.verifier", "etablissement"), Droit("absences.justifier", "etablissement"),
        Droit("assiduite.signaler", "etablissement"), Droit("notes.saisir", "mes_classes"), Droit("violations.declarer", "etablissement"),
        Droit("agenda.lieux.lire", "etablissement"), Droit("amenagements.lire", "designes"), Droit("eleves.annuaire", "etablissement"),
    )

    /** Seuls les modules d'origine sont figés : un module neuf a son propre test et ne change pas l'empreinte. */
    private val historiques = ModulesHistoriques.declarations.map { it.module }.toSet()

    private val dossier: File = File(System.getProperty("scolia.contrat") ?: "../../../contrat/mobile").canonicalFile

    private fun me(role: String, eleveId: String? = null, portee: String = "complete") =
        Me("u1", "p@ent.test", "e1", role, eleveId = eleveId, portee = portee)

    @Test
    fun espace_inchange_pour_chaque_profil_et_chaque_jeu_de_droits() {
        val sortie = StringBuilder()
        val profils = listOf(me("eleve", "x1"), me("parent"), me("prof"), me("prof", portee = "enrolement"))
        for (p in profils) {
            for (masque in 0 until (1 shl atomes.size)) {
                val droits = atomes.filterIndexed { i, _ -> masque and (1 shl i) != 0 }
                val e = Capacites.espacePour(p, droits)
                val historiques = ModulesHistoriques.declarations.map { it.module }.toSet()
                sortie.append(p.role).append('|').append(masque).append('|')
                    .append(e.modules.filter { it in historiques }.joinToString(",") { it.ordre.toString() }).append('|').append(e.enrolementRequis).append(e.enseigne).append('\n')
            }
        }
        // FNV-1a 64 bits : même calcul côté Swift (pas de dépendance de hachage), empreinte partagée dans le contrat.
        var h = -3750763034362895579L // 0xcbf29ce484222325
        for (b in sortie.toString().toByteArray()) { h = (h xor (b.toLong() and 0xff)) * 1099511628211L }
        val attendu = File(dossier, "regles/espaces_fnv.txt").readText().trim()
        assertEquals(attendu, java.lang.Long.toHexString(h).padStart(16, '0'))
    }
}
