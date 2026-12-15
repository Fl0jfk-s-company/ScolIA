package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * Orientation (socle 37, lecture seule) : décodage des fixtures `contrat/mobile/orientation/` (forme des réponses de
 * `ent-api/src/orientation_or3.rs`), chemins appelés, règle de visibilité et libellés.
 */
class OrientationTest {
    private val dossier: File = File(System.getProperty("scolia.contrat") ?: "../../../contrat/mobile", "orientation").canonicalFile

    private fun fixture(nom: String): String = File(dossier, "$nom.json").readText()

    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun rencontres_et_entretiens_se_decodent() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /orientation/eleves/e%201/rencontres" to ReponseHttp(200, fixture("rencontres")),
                "GET /orientation/eleves/e%201/entretiens" to ReponseHttp(200, fixture("entretiens")),
            ),
        )
        val c = client(s)
        val r = c.rencontresOrientation("e 1").single()
        assertEquals("Proposée : à confirmer", Orientation.libelleRencontre(r.etat))
        assertNull(r.faiteLe)
        val e = c.entretiensOrientation("e 1").single()
        assertEquals("Tenu", Orientation.libelleEntretien(e.etat))
        assertEquals("Rencontrer la conseillère d'orientation.", Orientation.suitesVisibles(e))
    }

    @Test
    fun les_suites_non_partagees_restent_cachees() {
        val e = EntretienOrientation(id = "1", motif = "m", etat = "tenu", suitesConvenues = "à voir", suitesPubliees = false)
        assertNull(Orientation.suitesVisibles(e))
    }

    @Test
    fun visible_de_l_eleve_et_de_la_famille_seulement() {
        val d = Orientation.DECLARATION
        fun ctx(p: Profil) = ContexteModule(p, emptyList(), false, emptySet())
        assertTrue(d.visiblePour(ctx(Profil.ELEVE)))
        assertTrue(d.visiblePour(ctx(Profil.FAMILLE)))
        assertFalse(d.visiblePour(ctx(Profil.PERSONNEL)))
        assertTrue(RegistreModules.declarations.any { it.module == Orientation.MODULE })
    }

    @Test
    fun reponse_de_la_famille_a_la_rencontre() = runTest {
        val s = FauxServeur(mapOf("POST /orientation/rencontres/r%201/reponse" to ReponseHttp(204, "")))
        val c = client(s)
        c.repondreRencontreOrientation("r 1", true, null, "k1")
        c.repondreRencontreOrientation("r 1", false, "  Je suis absent ce jour-là  ", "k2")
        assertEquals(2, s.recues.size)
        assertTrue(s.recues[0].corps!!.contains("\"accepte\":true"))
        assertTrue(s.recues[1].corps!!.contains("\"motif\":\"Je suis absent ce jour-là\""))
    }

    @Test
    fun seule_la_famille_repond_a_une_date_proposee() {
        val proposee = RencontreOrientation(id = "r", etat = "proposee")
        assertTrue(Orientation.repondable(proposee, Profil.FAMILLE))
        assertFalse(Orientation.repondable(proposee, Profil.ELEVE))
        assertFalse(Orientation.repondable(RencontreOrientation(id = "r", etat = "confirmee"), Profil.FAMILLE))
        assertFalse(Orientation.motifValide("   "))
        assertTrue(Orientation.motifValide("Indisponible"))
        assertFalse(Orientation.motifValide("x".repeat(501)))
    }
}
