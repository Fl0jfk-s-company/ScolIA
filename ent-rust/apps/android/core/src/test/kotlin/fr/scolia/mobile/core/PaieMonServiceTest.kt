package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.io.File
import java.time.LocalDate
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * « Mon service » (socle 49, RH-M1) : décodage des fixtures `contrat/mobile/paie_mon_service/` (identiques à ce que sérialise
 * `ent-types`, test `mon_service_mobile`), requêtes émises, liste blanche, textes. Aucun montant n'apparaît.
 */
class PaieMonServiceTest {
    private val dossier: File = File(System.getProperty("scolia.contrat") ?: "../../../contrat/mobile", "paie_mon_service").canonicalFile

    private fun fixture(nom: String): String = File(dossier, "$nom.json").readText()

    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val etat = "88888888-8888-8888-8888-888888888888"
    private val ligne = "99999999-9999-9999-9999-999999999999"

    @Test
    fun compteurs_decodes_et_phrases() = runTest {
        val s = FauxServeur(mapOf("GET /rh/compteurs/moi" to ReponseHttp(200, fixture("soldes"))))
        val l = client(s).paieMesCompteurs()
        assertEquals(2, l.size)
        assertEquals("12,5 jours", PaieMonService.phraseSolde(l[0]))
        assertEquals("-3,25 heures", PaieMonService.phraseSolde(l[1]))
        assertEquals("1 jour", PaieMonService.phraseSolde(l[0].copy(soldeMilli = 1000)))
        assertEquals("0 jours", PaieMonService.phraseSolde(l[0].copy(soldeMilli = 0)))
    }

    @Test
    fun engagements_decodes_sans_montant() = runTest {
        val s = FauxServeur(mapOf("GET /rh/moi/engagements" to ReponseHttp(200, fixture("engagements"))))
        val l = client(s).paieMesEngagements()
        assertEquals(2, l.size)
        assertEquals("Assistant d'éducation", PaieMonService.libelleNature(l[0].natureEngagement))
        assertEquals(
            "Contractuel de droit public · payé par l'EPLE mutualisateur · ScolIA suit et transmet un état à l'employeur payeur",
            PaieMonService.phraseEngagement(l[0]),
        )
        assertEquals(PaieMonService.REGIME_NON_FIXE, PaieMonService.phraseEngagement(l[1]))
        assertEquals("depuis le 1 septembre 2026", PaieMonService.phrasePeriode(l[0]))
        assertEquals("du 1 septembre 2026 au 31 août 2027", PaieMonService.phrasePeriode(l[1]))
        assertFalse(fixture("engagements").contains("montant") || fixture("engagements").contains("centimes"))
    }

    @Test
    fun etat_de_service_decode_et_phrase() = runTest {
        val s = FauxServeur(mapOf("GET /rh/moi/etat-service?mois=2026-12-01" to ReponseHttp(200, fixture("etat_service"))))
        val l = client(s).paieMonEtatService("2026-12-01")
        assertEquals(1, l.size)
        assertEquals("Préparé", PaieMonService.libelleEtat(l[0].etat))
        assertTrue(PaieMonService.contestable(l[0]))
        assertFalse(PaieMonService.contestable(l[0].copy(etat = "arrete")))
        assertEquals("Absence du 3 décembre 2026 au 4 décembre 2026", PaieMonService.phraseLigne(l[0].lignes[0]))
        assertEquals("Suppléance le 10 décembre 2026 · 3,50 h", PaieMonService.phraseLigne(l[0].lignes[1]))
        assertEquals("décembre 2026", PaieMonService.moisEnLettres(l[0].mois))
    }

    @Test
    fun contestation_envoyee_avec_objet_echappe() = runTest {
        val s = FauxServeur(mapOf("POST /rh/etats/$etat/contestations" to ReponseHttp(200, fixture("contestation"))))
        val c = client(s).paieContesterEtat(etat, ligne, "  J'étais \"présent\" le 4\n ")
        assertEquals(false, c.traitee)
        val r = s.recues.single()
        assertEquals("POST", r.methode)
        assertEquals("""{"ligne_id":"$ligne","objet":"J'étais \"présent\" le 4"}""", r.corps)
    }

    @Test
    fun chaque_requete_est_dans_la_liste_blanche() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /rh/compteurs/moi" to ReponseHttp(200, fixture("soldes")),
                "GET /rh/moi/engagements" to ReponseHttp(200, fixture("engagements")),
                "GET /rh/moi/etat-service?mois=2026-12-01" to ReponseHttp(200, fixture("etat_service")),
                "POST /rh/etats/$etat/contestations" to ReponseHttp(200, fixture("contestation")),
            ),
        )
        val c = client(s)
        c.paieMesCompteurs()
        c.paieMesEngagements()
        c.paieMonEtatService("2026-12-01")
        c.paieContesterEtat(etat, null, "Erreur de période")
        val liste = File(dossier.parentFile, "routes.d/paie_mon_service.txt").readLines().map { it.trim() }.filter { it.isNotEmpty() && !it.startsWith("#") }
        assertEquals(4, s.recues.size)
        s.recues.forEach { r ->
            val chemin = r.url.substringAfter(FauxServeur.BASE).substringBefore('?').replace(etat, "{id}")
            assertTrue("${r.methode} $chemin" in liste, "hors liste : ${r.methode} ${r.url}")
        }
    }

    @Test
    fun mois_et_regles_limites() {
        assertEquals("2026-12-01", PaieMonService.premierDuMois(LocalDate.of(2026, 12, 17)))
        assertEquals("2026-11-01", PaieMonService.moisPrecedent("2026-12-17"))
        assertEquals("2025-12-01", PaieMonService.moisPrecedent("2026-01-05"))
        assertEquals("2027-01-01", PaieMonService.moisSuivant("2026-12-01"))
        assertEquals("pas une date", PaieMonService.moisSuivant("pas une date"))
        assertEquals("pas une date", PaieMonService.date("pas une date"))
        assertFalse(PaieMonService.objetValide("ab"))
        assertTrue(PaieMonService.objetValide("abc"))
        assertFalse(PaieMonService.objetValide("x".repeat(301)))
        assertEquals("Autre", PaieMonService.libelleNatureLigne("inconnue"))
        assertEquals("nouveau regime", PaieMonService.libelleRegime("nouveau_regime"))
    }
}
