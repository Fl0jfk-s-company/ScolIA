package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Mon BTS (socle 51, PBA3-b, lecture seule) : décodage de la fixture, route appelée, règle de visibilité et libellés. */
class PostbacBtsTest {
    private val dossier: File = File(System.getProperty("scolia.contrat") ?: "../../../contrat/mobile", "postbac_bts").canonicalFile

    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun ma_page_decode_et_se_libelle() = runTest {
        val s = FauxServeur(mapOf("GET /postbac/bts/moi" to ReponseHttp(200, File(dossier, "moi.json").readText())))
        val v = client(s).monBts()
        val c = v.candidatures.single()
        assertEquals("MCO", c.specialiteCode)
        assertEquals("Contrôle en cours de formation", PostbacBts.libelleMode(c.modes[0].mode))
        assertEquals("Épreuve ponctuelle", PostbacBts.libelleMode(c.modes[1].mode))
        assertEquals("E4", c.ccfAVenir.single().epreuveCode)
        assertEquals("Acquis", PostbacBts.etatCredit(c.credits[0]))
        assertEquals("Proposé, à confirmer par l'équipe", PostbacBts.etatCredit(c.credits[1]))
        assertEquals("6 crédit(s) acquis sur 10", PostbacBts.totalCredits(c))
        assertEquals("Bénéfice de l'épreuve E4 valable jusqu'à la session 2028", PostbacBts.libelleBenefice(v.benefices.single()))
        assertEquals("6 crédits, conseil consulté le 10/12/2026", PostbacBts.libelleAttestation(v.attestations.single(), "10/12/2026"))
        assertEquals("2027-01-11", v.stages.single().du)
        assertEquals(listOf("GET /postbac/bts/moi"), s.recues.map { "${it.methode} ${it.url.removePrefix(FauxServeur.BASE)}" })
    }

    @Test
    fun credit_retire_avec_motif_et_non_decide() {
        val retire = CreditBts("E1", "U1", "Épreuve E1", 4, acquis = false, motif = "Pièce invalide")
        assertEquals("Retiré : Pièce invalide", PostbacBts.etatCredit(retire))
        assertEquals("Pas encore décidé", PostbacBts.etatCredit(CreditBts("E2", "U2", "Épreuve E2", 2)))
        assertEquals("1 crédit", PostbacBts.credits(1))
    }

    @Test
    fun visible_de_l_etudiant_seulement() {
        val d = PostbacBts.DECLARATION
        fun ctx(p: Profil) = ContexteModule(p, emptyList(), false, emptySet())
        assertTrue(d.visiblePour(ctx(Profil.ELEVE)))
        assertFalse(d.visiblePour(ctx(Profil.FAMILLE)))
        assertFalse(d.visiblePour(ctx(Profil.PERSONNEL)))
        assertTrue(RegistreModules.declarations.any { it.module == PostbacBts.MODULE })
    }
}
