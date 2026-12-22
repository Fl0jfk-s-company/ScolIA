package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** « Mes congés et mon contrat » (socle 49, RH-M1) : décodage du JSON du serveur, textes, droits. */
class PaieCompteursTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun soldes_et_contrats_sont_decodes_et_formates() = runTest {
        val s = FauxServeur(mapOf(
            "GET /rh/compteurs/moi" to ReponseHttp(200, """[{"code":"CP","libelle":"Congés payés","unite":"jours","solde_milli":12500},{"code":"RTT","libelle":"Modulation","unite":"heures","solde_milli":-1000}]"""),
            "GET /rh/mes-contrats" to ReponseHttp(200, """[{"id":"c1","salarie_id":"s","type_contrat":"cdi","du":"2020-09-01","au":null,"quotite_bps":8000,"quotite_effective_bps":8000,"etat":"en_cours","avenants":[]},{"id":"c0","type_contrat":"cdd","du":"2019-09-01","au":"2020-06-30","etat":"annule"}]"""),
        ))
        val c = client(s)
        val soldes = c.paieMesSoldes()
        assertEquals("12,5 jours", PaieCompteurs.solde(soldes[0]))
        assertEquals("-1 heure", PaieCompteurs.solde(soldes[1]))
        assertEquals("1 jour", PaieCompteurs.solde(MonSolde("X", "x", "jours", 1000)))
        assertEquals("0 jour", PaieCompteurs.solde(MonSolde("X", "x", "jours", 0)))
        assertEquals("0,25 jour", PaieCompteurs.solde(MonSolde("X", "x", "jours", 250)))
        val contrats = PaieCompteurs.visibles(c.paieMesContrats())
        assertEquals(listOf("c1"), contrats.map { it.id })
        assertEquals("Du 01/09/2020, sans date de fin · 80 %", PaieCompteurs.periode(contrats[0]))
        assertEquals("CDI", PaieCompteurs.libelleType("cdi"))
        assertEquals("En cours", PaieCompteurs.libelleEtat("en_cours"))
        assertEquals("87,5 %", PaieCompteurs.quotite(8750))
    }

    @Test
    fun le_module_est_pour_le_personnel() {
        fun me(role: String, eleve: String? = null) = Me("u1", "x@y.fr", "e1", role, eleve)
        assertTrue(Capacites.espacePour(me("prof"), emptyList()).contient(PaieCompteurs.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(PaieCompteurs.MODULE))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(PaieCompteurs.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "paie_compteurs",
            mapOf(
                "soldes" to { c -> c.paieMesSoldes() },
                "contrats" to { c -> c.paieMesContrats() },
            ),
        )
    }
}
