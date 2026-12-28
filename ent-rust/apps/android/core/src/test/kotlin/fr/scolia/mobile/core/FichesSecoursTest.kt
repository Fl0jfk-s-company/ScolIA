package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Fiches d'urgence hors ligne (SAN-223) : garde, expiration, effacements, confidentialité. */
class FichesSecoursTest {
    private val debut = java.time.Instant.parse("2027-04-08T06:00:00Z").toEpochMilli()
    private val fin = java.time.Instant.parse("2027-04-11T18:00:00Z").toEpochMilli()
    private val brut = """{"sortie_id":"s1","titre":"Voyage","efface_apres":"2027-04-11T18:00:00Z","note_pays":null,"numeros_pays":null,
        "fiches":[{"eleve_id":"e1","nom":"Martin","prenom":"Léa","joignables":[{"personne_id":"p1","nom":"Anne","telephone":"06 39 98 00 01"}],
        "filigrane":"Fiche confidentielle, Julie"}]}"""

    private var t = debut
    private val cache = CacheMemoire()
    private val coffre = CoffreFichesSecours(cache) { t }

    private fun recues(json: String = brut) = FichesRecues(
        ApiClient(FauxServeur.BASE, FauxServeur(emptyMap())).decoder(json, FichesSecours.serializer()),
        json,
    )

    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" })

    private fun suivi(etat: String, encadrant: Boolean = true) =
        ReponseHttp(200, """{"sortie":{"etat":"$etat"},"acces":{"porteur":false,"encadrant":$encadrant,"detail":true}}""")

    @Test
    fun la_reponse_du_serveur_est_gardee_telle_quelle_jusqu_a_l_heure_donnee() {
        assertTrue(coffre.garder("base|u1", recues()))
        assertEquals(brut, cache.lire(FichesSecoursRegles.cle("s1"))!!.json)
        assertEquals(listOf("s1"), coffre.liste("base|u1").map { it.sortieId })
        assertTrue(coffre.liste("base|u2").isEmpty())
        t = fin - 1
        assertNotNull(coffre.lire("s1"))
        t = fin
        assertNull(coffre.lire("s1"))
        assertTrue(coffre.liste("base|").isEmpty())
        assertEquals(0, cache.taille)
    }

    @Test
    fun la_purge_et_la_fin_de_session_effacent() {
        coffre.garder("base|u1", recues())
        cache.purgerEchues(fin)
        assertEquals(0, cache.taille)
        coffre.garder("base|u1", recues())
        coffre.toutEffacer()
        assertEquals(0, cache.taille)
        coffre.garder("base|u1", recues())
        cache.toutEffacer()
        assertNull(coffre.lire("s1"))
    }

    @Test
    fun heure_passee_ou_illisible_rien_n_est_garde() {
        t = fin
        assertFalse(coffre.garder("base|u1", recues()))
        t = debut
        assertFalse(coffre.garder("base|u1", recues(brut.replace("2027-04-11T18:00:00Z", "bientot"))))
        assertEquals(0, cache.taille)
        assertNull(FichesSecoursRegles.effacement("2027-04-11T18:00:00Z", fin))
        assertEquals(debut + DureeCache.PLAFOND_VOYAGE_MS, FichesSecoursRegles.effacement("2027-09-01T00:00:00Z", debut))
    }

    @Test
    fun horloge_reculee_efface() {
        coffre.garder("base|u1", recues())
        t = debut - 60_000
        assertNull(coffre.lire("s1"))
    }

    @Test
    fun etats_qui_conservent() {
        assertTrue(FichesSecoursRegles.aConserver("prete", false))
        assertTrue(FichesSecoursRegles.aConserver("en_cours", false))
        assertTrue(FichesSecoursRegles.aConserver("rentree", false))
        assertFalse(FichesSecoursRegles.aConserver("rentree", true))
        listOf("close", "annulee", "preparation", "ouverte", "").forEach { assertFalse(FichesSecoursRegles.aConserver(it, false)) }
    }

    @Test
    fun verification_en_ligne_cloture_et_retrait_effacent() = runTest {
        val cas = listOf(
            mapOf("GET /voyages/s1" to suivi("close")),
            mapOf("GET /voyages/s1" to suivi("en_cours", encadrant = false)),
            mapOf("GET /voyages/s1" to suivi("rentree"), "GET /sante/sorties/s1/recapitulatif" to ReponseHttp(200, """{"volet_clos":true}""")),
            mapOf("GET /voyages/s1" to ReponseHttp(403, "non")),
            emptyMap(),
        )
        for (routes in cas) {
            coffre.garder("base|u1", recues())
            assertTrue(coffre.verifier("base|u1", client(FauxServeur(routes))), "$routes")
            assertEquals(0, cache.taille)
        }
    }

    @Test
    fun verification_sans_reseau_ou_serveur_en_panne_garde() = runTest {
        coffre.garder("base|u1", recues())
        assertFalse(coffre.verifier("base|u1", client(FauxServeur(emptyMap()).also { it.horsLigne = true })))
        assertFalse(coffre.verifier("base|u1", client(FauxServeur(mapOf("GET /voyages/s1" to ReponseHttp(500, ""))))))
        assertFalse(coffre.verifier("base|u1", client(FauxServeur(mapOf("GET /voyages/s1" to suivi("prete"))))))
        assertNotNull(coffre.lire("s1"))
        assertFailsWith<ErreurApi.NonAuthentifie> {
            coffre.verifier("base|u1", ApiClient(FauxServeur.BASE, FauxServeur(emptyMap()), jeton = { null }))
        }
    }

    @Test
    fun rien_de_sensible_dans_les_toString() {
        val f = recues().fiches
        listOf(f.toString(), f.fiches.first().toString()).forEach {
            assertFalse(it.contains("Martin") || it.contains("06 39"), it)
        }
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "sante_fiches_sortie",
            mapOf(
                "fiches" to { c -> c.fichesSecours("s1") },
                "volet" to { c -> c.voletSortie("s1") },
            ),
        )
    }
}
