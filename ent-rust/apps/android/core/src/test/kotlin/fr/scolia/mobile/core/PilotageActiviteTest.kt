package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** « Mon activité » et « L'établissement en chiffres » (socle 47, lecture seule) : décodage, phrases, droits, fixtures du contrat. */
class PilotageActiviteTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    @Test
    fun mon_activite_se_lit_en_trois_lignes_sans_calcul() = runTest {
        val s = FauxServeur(mapOf(
            "GET /pilotage/mon-activite" to ReponseHttp(200, """{"appels_annee":140,"appels_mois":12,"cahier_annee":90,"cahier_mois":8,"notes_annee":300,"notes_mois":0}"""),
        ))
        val a = client(s).monActivite()
        assertEquals(
            listOf(
                "Appels faits" to "12 ce mois-ci, 140 cette année",
                "Séances renseignées au cahier de textes" to "8 ce mois-ci, 90 cette année",
                "Notes saisies" to "0 ce mois-ci, 300 cette année",
            ),
            PilotageActivite.lignes(a),
        )
        assertTrue(s.recues.all { it.methode == "GET" })
    }

    @Test
    fun les_pages_publiees_se_lisent_telles_que_figees() = runTest {
        val s = FauxServeur(mapOf(
            "GET /pilotage/publications" to ReponseHttp(200, """[{"id":"p1","titre":"L'établissement en chiffres","presentation":"","publiee_le":"18/12/2026 à 10h00","periode":"01/12/2026 au 31/12/2026","chiffres":[{"indicateur_code":"effectifs.au_jour","libelle":"élèves présents dans l'établissement","valeur":"412"}]}]"""),
        ))
        val l = client(s).publicationsChiffres()
        assertEquals("Chiffres du 01/12/2026 au 31/12/2026, publiés le 18/12/2026 à 10h00.", PilotageChiffres.entete(l.single()))
        assertEquals("Élèves présents dans l'établissement : 412", PilotageChiffres.ligne(l.single().chiffres.single()))
        assertTrue(s.recues.all { it.methode == "GET" })
    }

    @Test
    fun les_modules_se_montrent_selon_les_droits() {
        assertTrue(Capacites.espacePour(me("prof"), listOf(Droit("pilotage.mon_activite", "etablissement"))).contient(PilotageActivite.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("cahier.ecrire", "mes_classes"))).contient(PilotageActivite.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(PilotageActivite.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(PilotageChiffres.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(PilotageChiffres.MODULE))
        assertTrue(Capacites.espacePour(me("prof"), listOf(Droit("pilotage.lire", "etablissement"))).contient(PilotageChiffres.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "pilotage_activite",
            mapOf(
                "mon_activite" to { c -> c.monActivite() },
                "publications" to { c -> c.publicationsChiffres() },
                "publications_vide" to { c -> c.publicationsChiffres() },
            ),
        )
    }
}
