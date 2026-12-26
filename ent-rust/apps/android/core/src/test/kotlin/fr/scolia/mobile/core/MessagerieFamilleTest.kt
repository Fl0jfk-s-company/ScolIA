package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Nouveau message d'une famille ou d'un élève, et pièces jointes reçues : mêmes routes que le web. */
class MessagerieFamilleTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private val fil = """{"fil":{"id":"f1","eleve_id":"e1","sujet":"Sortie","created_by_user_id":"u","created_at":"2026-12-24T10:00:00Z","last_message_at":"2026-12-24T10:00:00Z"},"messages":[]}"""

    @Test
    fun seuls_famille_et_eleve_ecrivent_ici() {
        assertTrue(MessagerieFamille.peutEcrire(Profil.FAMILLE))
        assertTrue(MessagerieFamille.peutEcrire(Profil.ELEVE))
        assertFalse(MessagerieFamille.peutEcrire(Profil.PERSONNEL))
    }

    @Test
    fun envoi_sur_la_route_du_web_avec_la_meme_cle() = runTest {
        val s = FauxServeur(mapOf("POST /messages/fils" to ReponseHttp(201, fil)))
        val corps = EcrireFamille.corps("e1", " Sortie ", "Bonjour")
        val r = client(s).ecrireALaFamille(corps, cle = "k1")
        assertEquals("Votre message est envoyé.", MessagerieFamille.libelleEnvoye(r))
        val req = s.recues.single()
        assertEquals("k1", req.entetes["Idempotency-Key"])
        assertEquals(setOf("eleve_id", "sujet", "message"), Json.parseToJsonElement(req.corps!!).jsonObject.keys)
    }

    @Test
    fun enfants_ouverts_a_la_messagerie() = runTest {
        val s = FauxServeur(mapOf("GET /famille/enfants?pour=messagerie" to ReponseHttp(200, """[{"id":"e1","nom":"Potter","prenom":"Harry"}]""")))
        assertEquals("Harry Potter", client(s).enfantsMessagerie().single().nomComplet)
    }

    @Test
    fun piece_lue_par_la_route_du_web() = runTest {
        val octets = byteArrayOf(1, 2, 3)
        val s = FauxServeur(mapOf("GET /messages/pieces/p1" to ReponseHttp(200, "", octets)))
        assertContentEquals(octets, client(s).octetsPieceMessage("p1"))
    }

    @Test
    fun genre_et_taille() {
        assertEquals(GenrePiece.PDF, PiecesMessage.genre("application/pdf"))
        assertEquals(GenrePiece.IMAGE, PiecesMessage.genre(" IMAGE/PNG "))
        assertEquals(GenrePiece.TEXTE, PiecesMessage.genre("text/plain"))
        assertEquals(GenrePiece.AUTRE, PiecesMessage.genre("text/html"))
        assertEquals("512 o", PiecesMessage.taille(512))
        assertEquals("200 Ko", PiecesMessage.taille(204_800))
    }
}
