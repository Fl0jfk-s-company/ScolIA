package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Livret scolaire du lycée (socle 23, lot B11) : visibilité, saisie, requêtes émises, décodage des fixtures du contrat. */
class LslLivretTest {
    private val dossier: File = File(System.getProperty("scolia.contrat") ?: "../../../contrat/mobile", "lsl_livret").canonicalFile

    private fun fixture(nom: String): String = File(dossier, "$nom.json").readText()

    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private fun ctx(profil: Profil, vararg actions: String) =
        ContexteModule(profil, actions.map { Droit(it, "etablissement") }, false, emptySet())

    @Test
    fun module_visible_selon_le_profil_et_le_droit() {
        assertTrue(LslLivret.DECLARATION.visiblePour(ctx(Profil.ELEVE)))
        assertTrue(LslLivret.DECLARATION.visiblePour(ctx(Profil.FAMILLE)))
        assertTrue(LslLivret.DECLARATION.visiblePour(ctx(Profil.PERSONNEL, "lsl.saisir")))
        // Sans le droit de saisie, le personnel ne voit rien ; le droit de viser seul n'ouvre pas ce module mobile.
        assertFalse(LslLivret.DECLARATION.visiblePour(ctx(Profil.PERSONNEL)))
        assertFalse(LslLivret.DECLARATION.visiblePour(ctx(Profil.PERSONNEL, "lsl.viser")))
        assertEquals(99, LslLivret.MODULE.ordre)
        assertEquals("LSL_LIVRET", LslLivret.MODULE.name)
    }

    @Test
    fun saisie_et_corps() {
        assertEquals("Rédigez l'appréciation.", LslLivret.erreurAppreciation("   "))
        assertNull(LslLivret.erreurAppreciation("Bon trimestre."))
        assertNull(LslLivret.erreurAppreciation("a".repeat(600)))
        assertEquals("L'appréciation ne doit pas dépasser 600 caractères.", LslLivret.erreurAppreciation("a".repeat(601)))
        assertNull(LslLivret.erreurAppreciation(" " + "a".repeat(600) + " "))
        assertNotNullMessage(LslLivret.erreurMessage("ab"))
        assertNull(LslLivret.erreurMessage(" abc "))
        assertNull(LslLivret.erreurMessage("a".repeat(800)))
        assertNotNullMessage(LslLivret.erreurMessage("a".repeat(801)))
        val e = LslLivretAppreciation("e1", "Martin", "Léa", "1re A", "Ancien.", "brouillon", 2)
        val c = LslLivret.corpsAppreciation("c1", e, "  Nouveau.  ", true)
        assertEquals(LslLivretSaisieBody("c1", "e1", "Nouveau.", true, 2), c)
        assertEquals("Léa Martin", LslLivret.nomComplet("Léa", "Martin"))
        assertEquals("Très favorable", LslLivret.libelleAvis("tres_favorable"))
        assertEquals("Doit faire ses preuves", LslLivret.libelleAvis("doit_faire_ses_preuves"))
        assertEquals("Pas encore rédigée", LslLivret.libelleEtat(null))
        assertEquals("1re A — Validée", LslLivret.resume(e.copy(etat = "validee")))
    }

    private fun assertNotNullMessage(m: String?) = assertTrue(m != null && m.isNotBlank())

    @Test
    fun demande_possible_seulement_si_avis_vise_et_rien_en_attente() {
        val vise = LslLivretMoi("e1", "Martin", "Léa", avis = "favorable", viseLe = "2026-12-05T14:30:00Z")
        assertTrue(LslLivret.peutDemander(vise))
        assertFalse(LslLivret.peutDemander(vise.copy(avis = null, viseLe = null)))
        val attente = LslLivretDemande("d1", "Pourquoi ?", "2026-12-10T09:00:00Z", null)
        assertFalse(LslLivret.peutDemander(vise.copy(demandes = listOf(attente))))
        assertTrue(LslLivret.peutDemander(vise.copy(demandes = listOf(attente.copy(reponse = "Voici.")))))
        assertEquals("En attente de réponse", LslLivret.libelleDemande(attente))
        assertEquals("Réponse reçue", LslLivret.libelleDemande(attente.copy(reponse = "Voici.")))
    }

    @Test
    fun restantes_compte_les_appreciations_non_validees() {
        val a = LslLivretAppreciation("e1", "N", "P", "1re A", "t", "validee", 1)
        val b = LslLivretAppreciation("e2", "N", "P", "1re A", "t", "brouillon", 1)
        val c = LslLivretAppreciation("e3", "N", "P", "1re A")
        assertEquals(2, LslLivret.restantes(LslLivretCours("c1", "Histoire", listOf(a, b, c))))
    }

    @Test
    fun lectures_decodees_depuis_les_fixtures() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /lsl/mes-cours" to ReponseHttp(200, corpsDe("mes_cours")),
                "GET /lsl/moi" to ReponseHttp(200, corpsDe("moi")),
            ),
        )
        val c = client(s)
        val cours = c.lslMesCours().single()
        assertEquals("Histoire-géographie 1re A", cours.libelle)
        assertEquals(2, cours.eleves[0].version)
        assertEquals("brouillon", cours.eleves[0].etat)
        assertNull(cours.eleves[1].texte)
        assertEquals(0, cours.eleves[1].version)
        val livrets = c.lslMoi()
        assertEquals(2, livrets.size)
        assertEquals("Favorable", LslLivret.libelleAvis(livrets[0].avis!!))
        assertEquals(2, livrets[0].engagements.size)
        assertFalse(LslLivret.peutDemander(livrets[0]), "une demande attend encore sa réponse")
        assertNull(livrets[1].avis)
        assertFalse(LslLivret.peutDemander(livrets[1]))
    }

    /** Le corps d'une fixture (la réponse que le serveur sérialise). */
    private fun corpsDe(nom: String): String {
        val brut = kotlinx.serialization.json.Json.parseToJsonElement(fixture(nom)) as kotlinx.serialization.json.JsonObject
        return brut.getValue("corps").toString()
    }

    @Test
    fun ecritures_requetes_et_cles() = runTest {
        val s = FauxServeur(
            mapOf(
                "POST /lsl/appreciations" to ReponseHttp(200, "{}"),
                "POST /lsl/eleves/e%2F1/explications" to ReponseHttp(200, "{}"),
            ),
        )
        val c = client(s)
        val e = LslLivretAppreciation("e1", "Martin", "Léa", "1re A", null, null, 0)
        c.lslEnregistrerAppreciation(LslLivret.corpsAppreciation("c1", e, "Bon trimestre.", false), "k1")
        assertEquals(
            """{"cours_id":"c1","eleve_id":"e1","texte":"Bon trimestre.","valider":false,"version":0}""",
            s.recues[0].corps,
        )
        assertEquals("k1", s.recues[0].entetes["Idempotency-Key"])
        c.lslDemanderExplication("e/1", LslLivret.corpsMessage("  Pourquoi cet avis ?  "), "k2")
        assertEquals("""{"texte":"Pourquoi cet avis ?"}""", s.recues[1].corps)
        assertEquals("k2", s.recues[1].entetes["Idempotency-Key"])
        // Une intention change quand le texte, la version ou la validation change (autre clé d'idempotence).
        val a = LslLivret.corpsAppreciation("c1", e, "A.", false)
        assertTrue(LslLivret.intentionAppreciation(a) != LslLivret.intentionAppreciation(a.copy(valider = true)))
        assertTrue(LslLivret.intentionAppreciation(a) != LslLivret.intentionAppreciation(a.copy(version = 1)))
        assertTrue(LslLivret.intentionDemande("e1", LslLivretTexteBody("a")) != LslLivret.intentionDemande("e1", LslLivretTexteBody("b")))
    }

    @Test
    fun contrat_lsl_livret() = runTest {
        ContratModule.verifier(
            "lsl_livret",
            mapOf(
                "mes_cours" to { c -> c.lslMesCours() },
                "appreciation" to { c -> c.lslEnregistrerAppreciation(LslLivretSaisieBody("c1", "e1", "Bon trimestre.", false, 0)) },
                "moi" to { c -> c.lslMoi() },
                "demander" to { c -> c.lslDemanderExplication("e1", LslLivretTexteBody("Pourquoi cet avis ?")) },
            ),
        )
    }
}
