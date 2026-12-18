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
