package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Discipline D11, tranche 2 : file de traitement. */
class FileDisciplineTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)
    private fun l(id: String, gravite: String = "ordinaire", prise: String? = null, etat: String = "declare") =
        LigneFile(id, "INC-$id", "2027-03-08T10:15:00Z", "cour", gravite, etat, prisEnChargePar = prise, eleves = 2, elevesSansSuite = 1)

    @Test
    fun modules_pour_qui_a_les_droits() {
        assertTrue(Capacites.espacePour(me("vie_scolaire"), listOf(Droit("discipline.incidents.traiter", "etablissement"))).contient(FileDiscipline.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("discipline.observer", "mes_classes"))).contient(FileDiscipline.MODULE))
        assertFalse(Capacites.espacePour(me("eleve"), emptyList()).contient(FileDiscipline.MODULE))
    }

    @Test
    fun file_urgentes_et_prise_en_charge() = runTest {
        val f = listOf(l("1", "immediate"), l("2", "immediate", prise = "u", etat = "pris_en_charge"), l("3"))
        assertEquals(1, FileDiscipline.urgentes(f))
        assertTrue(FileDiscipline.prenable(f[0]))
        assertFalse(FileDiscipline.prenable(f[1]))
        assertEquals("3 incident(s) ouvert(s), dont 1 de gravité immédiate à prendre en charge.", FileDiscipline.resume(f))
        assertEquals("Aucun incident à traiter.", FileDiscipline.resume(emptyList()))
        assertTrue(FileDiscipline.detail(f[0]).contains("à prendre en charge"))
        val s = FauxServeur(mapOf("POST /discipline/incidents/i1/prise-en-charge" to ReponseHttp(204, "")))
        client(s).prendreEnChargeIncident("i1", "k2")
        assertEquals("k2", s.recues.single().entetes["Idempotency-Key"])
        assertEquals("{}", s.recues.single().corps)
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier("file_discipline", mapOf("file" to { c -> c.fileDiscipline() }))
    }
}

/** Discipline D11 : faits vus par la famille. */
class FaitsFamilleTest {
    @Test
    fun ordre_titre_et_complements() {
        val a = FaitFamille("1", "2027-02-02T14:00:00Z", "Salle de cours", emptyList(), "victime", null, null, "Traité")
        val b = FaitFamille("2", "2027-03-08T10:15:00Z", "Cour", listOf("Violence verbale"), "mis en cause", " Une altercation. ", "Entretien", "En cours de traitement")
        val l = FaitsFamille.ordonner(listOf(a, b))
        assertEquals(listOf("2", "1"), l.map { it.incidentId })
        assertEquals("Fait du 08/03/2027 · mis en cause", FaitsFamille.titre(b))
        assertEquals("Cour · Violence verbale · En cours de traitement", FaitsFamille.detail(b))
        assertEquals(listOf("Une altercation.", "Suite : Entretien"), FaitsFamille.complements(b))
        assertEquals(emptyList(), FaitsFamille.complements(a))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = kotlinx.coroutines.test.runTest {
        ContratModule.verifier("faits_famille", mapOf("faits" to { c -> c.faitsFamille("00000000-0000-0000-0000-000000000003") }))
    }
}

class VigilanceTest {
    @Test
    fun titreDetailEtSuites() {
        val a = AlerteVigilance("a", regle = "3 punitions en 15 jours", raisons = "3 punitions : 1/11", etat = "ouverte")
        assertEquals("Un élève", Vigilance.titre(a))
        assertEquals("Léa Martin (4B)", Vigilance.titre(a.copy(eleveNom = "Léa Martin", eleveClasse = "4B")))
        assertTrue(Vigilance.prenable(a))
        assertFalse(Vigilance.prenable(a.copy(prisEnChargePar = "u")))
        assertTrue(Vigilance.detail(a).contains("à prendre en charge"))
        assertEquals(6, Vigilance.SUITES.size)
        assertEquals("1 alerte(s) de vigilance, dont 1 à prendre en charge.", Vigilance.resume(listOf(a)))
    }
}
