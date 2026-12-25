package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.time.ZoneOffset
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * Messagerie entre collègues : module, règles d'affichage et contrat. Le JSON reprend les structures sérialisées par
 * `ent-db/src/msg_col.rs` (écrit à la main : pas encore de fixtures dorées `contrat/mobile/messagerie_collegues/`).
 */
class ColleguesTest {
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val conv = """{"id":"c1","nature":"salon","nom":"Salle des profs","description":"","visibilite":"tous","role_reserve":null,
        "general":true,"dernier_message_le":"2026-12-24T09:05:00.123456Z","dernier_extrait":"Bonjour","non_lus":2,"avis":"rien","membre":false,"gerant":false}"""

    private val piece = """{"id":"p1","message_id":"m1","nom":"plan.pdf","mime":"application/pdf","taille":2048,"etat":"en_quarantaine"}"""

    private val message = """{"id":"m1","auteur_user_id":"u2","auteur_nom":"Mme Martin","corps":"Bonjour","reponse_a":null,
        "cree_le":"2026-12-24T09:05:00Z","modifie_le":null,"retire":false,"de_moi":false,"pieces":[$piece]}"""

    private fun client(routes: Map<String, ReponseHttp>): Pair<ApiClient, FauxServeur> {
        val s = FauxServeur(routes)
        return ApiClient(FauxServeur.BASE, s, { "jeton" }, nouvelleCle = { "cle-contrat" }) to s
    }

    @Test
    fun module_pour_le_personnel_seulement() {
        assertTrue(Capacites.espacePour(me("prof"), emptyList()).contient(Collegues.MODULE))
        assertTrue(Capacites.espacePour(me("role_invente"), emptyList()).contient(Collegues.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(Collegues.MODULE))
        assertFalse(Capacites.espacePour(me("eleve", "x1"), emptyList()).contient(Collegues.MODULE))
    }

    @Test
    fun lectures_decodees_et_bonnes_routes() = runTest {
        val base = "GET /messagerie/collegues"
        val (c, s) = client(
            mapOf(
                "$base/annuaire" to ReponseHttp(200, """[{"user_id":"u2","nom":"Mme Martin","role":"prof"}]"""),
                "$base/annuaire?q=mar%20tin" to ReponseHttp(200, "[]"),
                "$base/conversations" to ReponseHttp(200, "[$conv]"),
                "$base/conversations/c1" to ReponseHttp(200, """{"conversation":$conv,"membres":[{"user_id":"u2","nom":"Mme Martin","role":"prof","gerant":true,"lu_le":"2026-12-24T09:00:00Z"}],"peut_gerer":false}"""),
                "$base/conversations/c1/messages?limite=50" to ReponseHttp(200, "[$message]"),
                "$base/conversations/c1/messages?limite=50&avant=m1" to ReponseHttp(200, "[]"),
            ),
        )
        assertEquals("Mme Martin", c.colAnnuaire().single().nom)
        assertTrue(c.colAnnuaire(" mar tin ").isEmpty())
        val l = c.colConversations().single()
        assertEquals(2, l.nonLus)
        assertTrue(l.general)
        assertTrue(c.colDetail("c1").membres.single().gerant)
        val m = c.colMessages("c1").single()
        assertEquals("En cours d'analyse", Collegues.libelleEtatPiece(m.pieces.single().etat))
        assertTrue(c.colMessages("c1", avant = "m1").isEmpty())
        assertTrue(s.recues.all { it.entetes["Idempotency-Key"] == null })
    }

    @Test
    fun ecritures_corps_et_routes() = runTest {
        val base = "/messagerie/collegues"
        val (c, s) = client(
            mapOf(
                "POST $base/directes" to ReponseHttp(200, conv),
                "POST $base/salons" to ReponseHttp(201, conv),
                "POST $base/conversations/c1/messages" to ReponseHttp(201, """{"id":"m9"}"""),
                "POST $base/conversations/c1/lu" to ReponseHttp(204, ""),
                "PUT $base/conversations/c1/avis" to ReponseHttp(204, ""),
                "DELETE $base/conversations/c1/membres/u" to ReponseHttp(204, ""),
                "PUT $base/messages/m1" to ReponseHttp(204, ""),
                "DELETE $base/messages/m1" to ReponseHttp(204, ""),
                "POST $base/messages/m1/pieces" to ReponseHttp(201, piece),
            ),
        )
        c.colOuvrirDirecte("u2")
        c.colCreerSalon(Collegues.corpsSalon(" Projet ", "", "role", "prof", listOf("b", "a")))
        assertEquals("m9", c.colEcrire("c1", ColNouveauMessage("m9", "Salut", avecPieces = true), cle = "k1").id)
        c.colMarquerLu("c1", "m1")
        c.colReglerAvis("c1", "tout")
        c.colRetirerMembre("c1", "u")
        c.colCorriger("m1", " corrigé ")
        c.colRetirer("m1")
        c.colJoindre("m1", ColPieceBody("plan.pdf", "application/pdf", "JVBERg=="))
        assertEquals("""{"user_id":"u2"}""", s.recues[0].corps)
        assertEquals("""{"nom":"Projet","description":"","visibilite":"role","role_reserve":"prof","membres":["a","b"]}""", s.recues[1].corps)
        assertEquals("""{"id":"m9","corps":"Salut","avec_pieces":true}""", s.recues[2].corps)
        assertEquals("k1", s.recues[2].entetes["Idempotency-Key"])
        assertEquals("""{"message_id":"m1"}""", s.recues[3].corps)
        assertEquals("""{"avis":"tout"}""", s.recues[4].corps)
        assertEquals("""{"corps":"corrigé"}""", s.recues[6].corps)
        assertEquals("""{"nom":"plan.pdf","mime":"application/pdf","contenu_base64":"JVBERg=="}""", s.recues[8].corps)
        assertTrue(s.recues.all { it.entetes["Idempotency-Key"] != null })
    }

    @Test
    fun saisies_validees() {
        assertNotNull(Collegues.erreurMessage("  ", avecPiece = false))
        assertNull(Collegues.erreurMessage("", avecPiece = true))
        assertNotNull(Collegues.erreurMessage("x".repeat(Collegues.CORPS_MAX + 1), avecPiece = false))
        assertNotNull(Collegues.erreurSalon(" ", ""))
        assertNotNull(Collegues.erreurSalon("x".repeat(81), ""))
        assertNull(Collegues.erreurSalon("Projet", ""))
        assertNull(Collegues.corpsSalon("n", "", "prive", "prof", emptyList()).roleReserve)
    }

    @Test
    fun libelles() {
        assertEquals("24/12 09:05", Collegues.quand("2026-12-24T09:05:00.123456Z", ZoneOffset.UTC))
        assertEquals("illisible", Collegues.quand("illisible"))
        assertNull(Collegues.libelleNonLus(0))
        assertEquals("3 non lus", Collegues.libelleNonLus(3))
        assertNull(Collegues.libelleEtatPiece("saine"))
        assertEquals("2 Ko", Collegues.libelleTaille(2048))
    }

    @Test
    fun fusion_de_la_derniere_page() {
        fun m(id: String, corps: String = id) = ColMessage(id, "u", "n", corps, creeLe = "")
        val affiches = listOf(m("a"), m("b"), m("c"))
        val relus = listOf(m("b"), m("c", "corrigé"), m("d"))
        val f = Collegues.fusionner(affiches, relus, page = 3)
        assertEquals(listOf("a", "b", "c", "d"), f.map { it.id })
        assertEquals("corrigé", f[2].corps)
        assertEquals(listOf("x", "y", "z"), Collegues.fusionner(affiches, listOf(m("x"), m("y"), m("z")), page = 3).map { it.id })
    }
}
