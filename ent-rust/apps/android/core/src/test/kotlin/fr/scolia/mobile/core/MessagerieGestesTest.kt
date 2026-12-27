package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Gestes sur une conversation : mêmes routes que le web, mêmes phrases. */
class MessagerieGestesTest {
    private fun mot(id: String, le: String, requise: Boolean = true, complete: Boolean = false, moi: Boolean = false) =
        MotCarnet(id, "f", "e", "information", "texte", le, requise, complete, moi)

    @Test
    fun seuls_les_mots_qui_attendent_ma_signature_les_plus_anciens_d_abord() {
        val mots = listOf(
            mot("b", "2026-12-02T10:00:00Z"),
            mot("signe", "2026-12-01T10:00:00Z", moi = true),
            mot("complet", "2026-12-01T10:00:00Z", complete = true),
            mot("sans", "2026-12-01T10:00:00Z", requise = false),
            mot("a", "2026-12-01T09:00:00Z"),
        )
        assertEquals(listOf("a", "b"), MessagerieGestes.aSigner(mots).map { it.messageId })
    }

    @Test
    fun on_ne_gere_que_ses_messages_non_retires() {
        assertTrue(MessagerieGestes.peutGerer("u", "bonjour", "u"))
        assertFalse(MessagerieGestes.peutGerer("v", "bonjour", "u"))
        assertFalse(MessagerieGestes.peutGerer("u", MessagerieGestes.MESSAGE_RETIRE, "u"))
    }

    @Test
    fun signalement_sur_la_route_du_web() = runTest {
        val s = FauxServeur(mapOf("POST /messagerie/fils/f1/signalements" to ReponseHttp(201, """{"fil_gele":true,"rappel":"3018"}""")))
        val c = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle" })
        val p = c.signalerConversation("f1", "harcelement")
        assertEquals("""{"motif":"harcelement"}""", s.recues.single().corps)
        assertEquals(
            "Signalement enregistré, la direction est prévenue. La conversation est conservée en l'état. Vous pouvez aussi appeler le 3018.",
            MessagerieGestes.annonceSignalement(p),
        )
    }
}
