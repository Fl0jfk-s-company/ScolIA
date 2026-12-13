package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * « Mes variables de paie » (socle 49, RH-M1) : décodage des fixtures `contrat/mobile/paie_variables/` (identiques à ce que
 * sérialise `ent-types`, test `variables_mobiles`), requêtes émises, liste blanche, textes.
 */
class PaieVariablesTest {
    private val dossier: File = File(System.getProperty("scolia.contrat") ?: "../../../contrat/mobile", "paie_variables").canonicalFile

    private fun fixture(nom: String): String = File(dossier, "$nom.json").readText()

    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val periode = "11111111-1111-1111-1111-111111111111"
    private val variable = "66666666-6666-6666-6666-666666666666"

    @Test
    fun periodes_decodees() = runTest {
        val s = FauxServeur(mapOf("GET /paie/mes-periodes" to ReponseHttp(200, fixture("periodes"))))
        val l = client(s).paieMesPeriodes()
        assertEquals(2, l.size)
        assertEquals("décembre 2026", PaieVariables.moisEnLettres(l[0].mois))
        assertEquals("Ouverte", PaieVariables.libelleEtatPeriode(l[0].etat))
        assertEquals("Arrêtée", PaieVariables.libelleEtatPeriode(l[1].etat))
    }

    @Test
    fun variables_decodees_et_phrasees() = runTest {
        val s = FauxServeur(mapOf("GET /paie/periodes/$periode/mes-variables" to ReponseHttp(200, fixture("variables"))))
        val l = client(s).paieMesVariables(periode)
        assertEquals(2, l.size)
        assertEquals("15,00 h", PaieVariables.phraseQuantite(l[0].unite, l[0].quantite))
        assertEquals("-30,00 €", PaieVariables.phraseQuantite(l[1].unite, l[1].quantite))
        assertEquals("Validée", PaieVariables.libelleEtatVariable(l[0].etat))
        assertEquals("Saisie à la main", PaieVariables.libelleSource(l[1].sourceType))
    }

    @Test
    fun contestation_envoyee_avec_motif_echappe() = runTest {
        val s = FauxServeur(mapOf("POST /paie/variables/$variable/contestation" to ReponseHttp(200, fixture("contestation"))))
        val c = client(s).paieContester(variable, "  Pas d'avance \"ce mois-ci\"\n ")
        assertEquals("ouverte", c.etat)
        val r = s.recues.single()
        assertEquals("""{"motif":"Pas d'avance \"ce mois-ci\""}""", r.corps)
    }

    @Test
    fun chaque_requete_est_dans_la_liste_blanche() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /paie/mes-periodes" to ReponseHttp(200, fixture("periodes")),
                "GET /paie/periodes/$periode/mes-variables" to ReponseHttp(200, fixture("variables")),
                "POST /paie/variables/$variable/contestation" to ReponseHttp(200, fixture("contestation")),
            ),
        )
        val c = client(s)
        c.paieMesPeriodes()
        c.paieMesVariables(periode)
        c.paieContester(variable, "Erreur de montant")
        val liste = File(dossier.parentFile, "routes.d/paie_variables.txt").readLines().map { it.trim() }.filter { it.isNotEmpty() && !it.startsWith("#") }
        s.recues.forEach { r ->
            val chemin = r.url.substringAfter(FauxServeur.BASE)
                .replace(periode, "{id}")
                .replace(variable, "{id}")
            assertTrue("${r.methode} $chemin" in liste, "hors liste : ${r.methode} ${r.url}")
        }
    }

    @Test
    fun regles_de_contestation_et_phrases_limites() {
        val ouverte = MaPeriodePaie("p", "2026-12-01", "ouverte")
        val arretee = MaPeriodePaie("p", "2026-11-01", "arretee")
        val v = MaVariablePaie("v", "Retenue", "centimes", -3000, false, "manuelle", "brouillon")
        assertTrue(PaieVariables.contestable(ouverte, v))
        assertFalse(PaieVariables.contestable(arretee, v))
        assertFalse(PaieVariables.contestable(ouverte, v.copy(etat = "annulee")))
        assertFalse(PaieVariables.motifValide("ab"))
        assertTrue(PaieVariables.motifValide("abc"))
        assertEquals("0,05 €", PaieVariables.euros(5))
        assertEquals("-0,25 h", PaieVariables.phraseQuantite("heure", -250))
        assertEquals("pas une date", PaieVariables.moisEnLettres("pas une date"))
        assertEquals("Retenue (régularisation d'un mois précédent)", PaieVariables.titre(v.copy(regularisation = true)))
    }
}
