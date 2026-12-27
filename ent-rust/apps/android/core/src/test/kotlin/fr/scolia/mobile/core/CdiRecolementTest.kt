package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Récolement du CDI et ISBN au scanner (socle 45, BIB9). */
class CdiRecolementTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun campagnes_scan_et_bilan() = runTest {
        val campagne = """{"id":"c1","libelle":"Juin","localisation_id":null,"ouvert_le":"2026-12-01","clos_le":null,"scannes":3}"""
        val s = FauxServeur(mapOf(
            "GET /cdi/recolements" to ReponseHttp(200, """[$campagne,{"id":"c0","libelle":"Ancienne","ouvert_le":"2025-06-01","clos_le":"2025-06-30","scannes":9}]"""),
            "POST /cdi/recolements/c1/scans" to ReponseHttp(200, campagne),
            "GET /cdi/recolements/c1/bilan" to ReponseHttp(200,
                """{"attendus":10,"scannes":3,"manquants_total":7,"manquants":[{"exemplaire_id":"x1","code_barres":"CDI1","titre":"Dune"}],
                    "en_pret_mais_presents":[],"mal_ranges":[],"inconnus":["ZZZ"]}"""),
        ))
        val c = client(s)
        assertEquals(listOf("c1"), RecolementCdiRegles.ouvertes(c.recolementsCdi()).map { it.id })
        assertEquals(3L, c.scannerRecolementCdi("c1", "CDI1", "k").scannes)
        assertEquals("""{"code_barres":"CDI1"}""", s.recues.last().corps)
        val b = c.bilanRecolementCdi("c1")
        assertEquals("3 scannés · 10 attendus · 7 manquants", RecolementCdiRegles.resume(b))
        assertEquals(listOf("ZZZ"), b.inconnus)
    }

    @Test
    fun le_code_scanne_est_borne() {
        assertEquals("CDI1", RecolementCdiRegles.code(" CDI1 "))
        assertNull(RecolementCdiRegles.code(""))
        assertNull(RecolementCdiRegles.code("a b"))
        assertNull(RecolementCdiRegles.code("x".repeat(41)))
    }

    @Test
    fun un_isbn_se_reconnait_a_sa_cle() {
        assertEquals("9782070368228", ComptoirCdi.isbn13("978-2-07-036822-8"))
        assertNull(ComptoirCdi.isbn13("9782070368229"))
        assertNull(ComptoirCdi.isbn13("1234567890128"))
        assertNull(ComptoirCdi.isbn13("CDI000012"))
    }

    @Test
    fun l_inventaire_exige_le_droit_exemplaires() {
        val me = Me("u1", "x@y.fr", "e1", "prof", null)
        assertTrue(Capacites.espacePour(me, listOf(Droit("cdi.exemplaires", "etablissement"))).contient(RecolementCdiRegles.MODULE))
        assertFalse(Capacites.espacePour(me, listOf(Droit("cdi.preter", "etablissement"))).contient(RecolementCdiRegles.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "cdi_recolement",
            mapOf(
                "campagnes" to { c -> c.recolementsCdi() },
                "scan" to { c -> c.scannerRecolementCdi("c1", "CDI000001", "k") },
                "bilan" to { c -> c.bilanRecolementCdi("c1") },
            ),
        )
    }
}
