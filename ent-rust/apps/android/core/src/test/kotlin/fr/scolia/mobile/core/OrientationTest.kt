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
}
