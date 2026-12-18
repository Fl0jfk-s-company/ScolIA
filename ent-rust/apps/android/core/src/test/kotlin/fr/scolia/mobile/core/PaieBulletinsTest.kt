package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * « Mes bulletins » (socle 49, RH16) : décodage des fixtures `contrat/mobile/paie_bulletins/` (identiques à ce que sérialise
 * `ent-types`, test `paie_rh16`), requêtes émises, liste blanche, textes et montants.
 */
class PaieBulletinsTest {
    private val dossier: File = File(System.getProperty("scolia.contrat") ?: "../../../contrat/mobile", "paie_bulletins").canonicalFile

    private fun fixture(nom: String): String = File(dossier, "$nom.json").readText()

    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val id = "11111111-1111-4111-8111-111111111111"

    @Test
    fun liste_decodee() = runTest {
        val s = FauxServeur(mapOf("GET /rh/moi/bulletins" to ReponseHttp(200, fixture("liste"))))
        val l = client(s).paieMesBulletins()
        assertEquals(2, l.size)
        assertEquals("décembre 2026", PaieBulletins.titreListe(l[0]))
        assertEquals("Brut 2 000,00 € · Net à payer 1 520,00 €", PaieBulletins.detailListe(l[0]))
        assertEquals("novembre 2026", PaieBulletins.titreListe(l[1]))
    }

    @Test
    fun detail_decode_et_groupe() = runTest {
        val s = FauxServeur(mapOf("GET /rh/moi/bulletins/$id" to ReponseHttp(200, fixture("detail"))))
        val b = client(s).paieMonBulletin(id)
        assertEquals(id, b.resume.id)
        assertEquals("1 520,00 €", PaieBulletins.euros(b.resume.netAPayerCentimes))
        assertEquals("80,00 €", PaieBulletins.euros(b.pasCentimes))
        val g = PaieBulletins.groupes(b)
        assertEquals(listOf("Gains", "Cotisations salariales"), g.map { it.first })
        assertEquals("Retraite de base (plafonnée)", PaieBulletins.libelleRubrique(g[1].second[0].rubrique))
        assertEquals("-138,00 €", PaieBulletins.euros(g[1].second[0].montantSalCentimes))
        assertEquals("6,9 %", PaieBulletins.taux(g[1].second[0].tauxSalPm!!))
        assertEquals("5 %", PaieBulletins.taux(b.pasTauxPm))
        assertFalse(fixture("detail").contains("empreinte"))
    }

    @Test
    fun chaque_requete_est_dans_la_liste_blanche() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /rh/moi/bulletins" to ReponseHttp(200, fixture("liste")),
                "GET /rh/moi/bulletins/$id" to ReponseHttp(200, fixture("detail")),
            ),
        )
        val c = client(s)
        c.paieMesBulletins()
        c.paieMonBulletin(id)
        val gabarits = File(dossier, "routes.txt").readLines().map { it.trim() }.filter { it.isNotEmpty() && !it.startsWith("#") }
        val regex = gabarits.map { g ->
            val (m, chemin) = g.split(" ", limit = 2)
            Regex("^$m " + chemin.split("/").joinToString("/") { seg ->
                if (seg.startsWith("{") && seg.endsWith("}")) "[^/?]+" else Regex.escape(seg)
            } + "$")
        }
        assertEquals(2, s.recues.size)
        for (r in s.recues) {
            val ligne = "${r.methode} ${r.url.removePrefix(FauxServeur.BASE).substringBefore('?')}"
            assertTrue(regex.any { it.matches(ligne) }, "$ligne hors de contrat/mobile/paie_bulletins/routes.txt")
            assertEquals("GET", r.methode, "lecture seule")
        }
    }

    @Test
    fun chemin_du_pdf_dans_la_liste_blanche() {
        val chemin = CheminsPaieBulletins.pdf(id)
        assertEquals("/rh/moi/bulletins/$id/pdf", chemin)
        val gabarits = File(dossier, "routes.txt").readLines().map { it.trim() }
        assertTrue(gabarits.contains("GET /rh/moi/bulletins/{id}/pdf"))
    }

    @Test
    fun le_pdf_est_telecharge_en_octets_et_la_requete_est_en_liste_blanche() = runTest {
        val s = FauxServeur(mapOf("GET /rh/moi/bulletins/$id/pdf" to ReponseHttp(200, "", "%PDF-1.4".toByteArray())))
        val octets = client(s).paieMonBulletinPdf(id)
        assertEquals("%PDF-1.4", String(octets))
        assertEquals("GET", s.recues.single().methode)
    }

    @Test
    fun montants_limites() {
        assertEquals("0,00 €", PaieBulletins.euros(0))
        assertEquals("0,05 €", PaieBulletins.euros(5))
        assertEquals("1 234 567,89 €", PaieBulletins.euros(123_456_789))
        assertEquals("-0,01 €", PaieBulletins.euros(-1))
        assertEquals("0 %", PaieBulletins.taux(0))
        assertEquals("0,24 %", PaieBulletins.taux(2_400))
        assertEquals("13/2026", PaieBulletins.periode(2026, 13))
        assertEquals("Prime exceptionnelle", PaieBulletins.libelleRubrique("prime_exceptionnelle"))
        assertEquals("Autres", PaieBulletins.libelleNature("inconnue"))
    }
}
