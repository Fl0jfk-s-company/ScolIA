package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * « Mon espace RH » (socle 49, RH-S1) : décodage des fixtures `contrat/mobile/paie_moi/` (identiques à ce que sérialise
 * `ent-types`, test `paie_moi`), requêtes émises, liste blanche, textes.
 */
class PaieMoiTest {
    private val dossier: File = File(System.getProperty("scolia.contrat") ?: "../../../contrat/mobile", "paie_moi").canonicalFile

    private fun fixture(nom: String): String = File(dossier, "$nom.json").readText()

    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun echeances_decodees_et_triees() = runTest {
        val s = FauxServeur(mapOf("GET /rh/moi/echeances" to ReponseHttp(200, fixture("echeances"))))
        val l = client(s).paieMesEcheances()
        assertEquals(2, l.size)
        assertEquals("Dépassée", PaieMoi.libelleNiveau(l[0].niveau))
        assertEquals("En retard de 6 jours", PaieMoi.phraseDelai(l[0].joursRestants))
        assertEquals("Fin de période d'essai", PaieMoi.libelleNature(l[1].nature))
        assertEquals("Dans 8 jours", PaieMoi.phraseDelai(l[1].joursRestants))
        assertEquals(l.map { it.le }, PaieMoi.trierEcheances(l.reversed()).map { it.le })
        assertEquals("15 décembre 2026", PaieMoi.date(l[1].le))
    }

    @Test
    fun visites_decodees_sans_avis() = runTest {
        val s = FauxServeur(mapOf("GET /rh/moi/visites" to ReponseHttp(200, fixture("visites"))))
        val l = client(s).paieMesVisites()
        assertEquals(2, l.size)
        assertEquals("Visite périodique", PaieMoi.libelleMotif(l[0].motif))
        assertEquals("Prévue le 20 décembre 2026", PaieMoi.detailVisite(l[0]))
        assertEquals("Réalisée le 3 novembre 2026", PaieMoi.detailVisite(l[1]))
        assertFalse(fixture("visites").contains("avis"))
    }

    @Test
    fun formations_obligatoires_decodees_et_dites() = runTest {
        val s = FauxServeur(mapOf("GET /rh/moi/obligations" to ReponseHttp(200, fixture("obligations"))))
        val l = client(s).paieMesObligations()
        assertEquals(2, l.size)
        assertEquals("Sauveteur secouriste du travail", PaieMoi.libelleFormation(l[0].type))
        assertEquals("À recycler avant le 10 janvier 2027", PaieMoi.phraseFormation(l[0]))
        assertEquals("Manquante", PaieMoi.libelleSituation(l[1].statut))
        assertEquals("Aucune attestation", PaieMoi.phraseFormation(l[1]))
    }

    @Test
    fun chaque_requete_est_dans_la_liste_blanche() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /rh/moi/echeances" to ReponseHttp(200, fixture("echeances")),
                "GET /rh/moi/visites" to ReponseHttp(200, fixture("visites")),
            ),
        )
        val c = client(s)
        c.paieMesEcheances()
        c.paieMesVisites()
        val liste = File(dossier, "routes.txt").readLines().map { it.trim() }.filter { it.isNotEmpty() && !it.startsWith("#") }
        s.recues.forEach { r ->
            assertTrue("${r.methode} ${r.url.substringAfter(FauxServeur.BASE)}" in liste, "hors liste : ${r.methode} ${r.url}")
        }
        assertTrue(s.recues.all { it.methode == "GET" }, "lecture seule")
    }

    @Test
    fun demande_d_iban_confirmee_par_mot_de_passe() = runTest {
        val s = FauxServeur(mapOf("POST /rh/moi/iban/s1" to ReponseHttp(201, "")))
        client(s).paieDemanderMonIban("s1", " FR7630006000011234567890189 ", "secret")
        assertEquals("POST", s.recues.single().methode)
    }

    @Test
    fun phrases_limites() {
        assertEquals("Aujourd'hui", PaieMoi.phraseDelai(0))
        assertEquals("Demain", PaieMoi.phraseDelai(1))
        assertEquals("En retard d'un jour", PaieMoi.phraseDelai(-1))
        assertEquals("Échéance", PaieMoi.libelleNature("inconnue"))
        assertEquals("pas une date", PaieMoi.date("pas une date"))
        assertEquals("", PaieMoi.detailVisite(MaVisite("periodique", "a_demander")))
    }
}
