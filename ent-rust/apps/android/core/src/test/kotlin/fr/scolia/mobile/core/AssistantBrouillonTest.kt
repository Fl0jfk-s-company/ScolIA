package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Assistant : message préparé, carte de confirmation, confirmation sans paramètre. */
class AssistantBrouillonTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val carte = """{"id":"b1","commande_code":"message.envoyer_brouillon","niveau":"N3","etat":"propose","apercu":"Objet : Réunion\nBonjour…","expire_le":"2026-12-13T21:00:00Z","elements":[],"mention":"Vous échangez avec un assistant automatique."}"""

    @Test
    fun consigne_controlee_et_corps_net() {
        assertEquals("Dites à l'assistant ce que le message doit contenir.", AssistantMessage.erreurConsigne(" \n"))
        assertNull(AssistantMessage.erreurConsigne("Inviter à la réunion de jeudi"))
        assertEquals("Consigne de 4000 caractères au plus.", AssistantMessage.erreurConsigne("a".repeat(4001)))
        val c = AssistantMessage.corps("e1", "  Réunion jeudi \r\n")
        assertEquals("Réunion jeudi", c.consigne)
        assertEquals("e1", c.eleveId)
    }

    @Test
    fun preparation_porte_consigne_et_eleve_seulement() = runTest {
        val s = FauxServeur(mapOf("POST /ia/messages/preparer" to ReponseHttp(200, """{"brouillon_id":"b1","apercu":"Objet : Réunion","mention":"m"}""")))
        val r = client(s).preparerMessage(AssistantMessage.corps("e1", "Réunion jeudi"))
        assertEquals("b1", r.brouillonId)
        val j = Json.parseToJsonElement(s.recues.single().corps!!).jsonObject
        assertEquals(setOf("consigne", "eleve_id"), j.keys)
        assertEquals("e1", j["eleve_id"]!!.jsonPrimitive.content)
    }

    @Test
    fun carte_n3_exige_le_deverrouillage_et_n_est_confirmable_que_proposee() = runTest {
        val s = FauxServeur(mapOf("GET /ia/brouillons/b1" to ReponseHttp(200, carte)))
        val b = client(s).brouillonIa("b1")
        assertTrue(AssistantMessage.exigeDeverrouillage(b))
        assertTrue(AssistantMessage.peutConfirmer(b))
        assertFalse(AssistantMessage.peutConfirmer(b.copy(etat = "execute")))
        assertFalse(AssistantMessage.exigeDeverrouillage(b.copy(niveau = "N1")))
        assertEquals("À relire et confirmer", AssistantMessage.libelleEtat(b.etat))
    }

    @Test
    fun confirmation_sans_aucun_parametre() = runTest {
        val s = FauxServeur(mapOf("POST /ia/brouillons/b1/confirmer" to ReponseHttp(200, """{"issue":"execute"}""")))
        val i = client(s).confirmerBrouillon("b1")
        assertEquals(AssistantMessage.ENVOYE, AssistantMessage.libelleIssue(i))
        assertTrue(s.recues.single().corps.isNullOrEmpty())
    }

    @Test
    fun texte_modifie_renvoie_un_nouvel_apercu_a_relire() = runTest {
        val s = FauxServeur(mapOf("POST /ia/brouillons/b1/confirmer" to ReponseHttp(200, """{"issue":"refuse_reverification","nouvel_apercu":"Objet : Réunion\nTexte modifié"}""")))
        val i = client(s).confirmerBrouillon("b1")
        assertEquals(AssistantMessage.RELIRE, AssistantMessage.libelleIssue(i))
        assertEquals("Objet : Réunion\nTexte modifié", i.nouvelApercu)
    }

    @Test
    fun abandon_sans_corps_de_reponse() = runTest {
        val s = FauxServeur(mapOf("POST /ia/brouillons/b1/abandonner" to ReponseHttp(204, "")))
        client(s).abandonnerBrouillon("b1")
        assertEquals("/ia/brouillons/b1/abandonner", s.recues.single().url.removePrefix(FauxServeur.BASE))
    }

    @Test
    fun refus_passkey_remonte_en_erreur() = runTest {
        val s = FauxServeur(mapOf("POST /ia/brouillons/b1/confirmer" to ReponseHttp(403, """{"error":"passkey requis"}""")))
        var refuse = false
        try { client(s).confirmerBrouillon("b1") } catch (e: ErreurApi) { refuse = true }
        assertTrue(refuse)
    }
}
