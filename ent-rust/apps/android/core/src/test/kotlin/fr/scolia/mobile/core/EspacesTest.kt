package fr.scolia.mobile.core

import kotlinx.coroutines.runBlocking
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class EspacesTest {
    private class Faux : Transport {
        val recues = mutableListOf<RequeteHttp>()
        var urlEnvoi = "https://stockage.exemple/seau/cle?sig=1"

        override suspend fun executer(requete: RequeteHttp): ReponseHttp {
            recues += requete
            return when {
                requete.url.endsWith("/depots") -> ReponseHttp(
                    200,
                    """{"resultat":"autorise","reservation_id":"r1","url":"$urlEnvoi","en_tetes":[["content-length","3"],["content-type","application/pdf"]],"expire_le":"2026-01-01T00:00:00Z","nom":"a.pdf","methode":"PUT"}""",
                )
                else -> ReponseHttp(200, "")
            }
        }
    }

    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private fun client(t: Transport) = ApiClient("https://etab.exemple", t, { "jeton" }, appli = "android/1.0 (build 1)", nouvelleCle = { "cle" })

    @Test
    fun `l envoi au magasin ne porte jamais le jeton et finit par la validation`(): Unit = runBlocking {
        val t = Faux()
        client(t).envoyerFichierEspace("e1", null, "a.pdf", "application/pdf", byteArrayOf(1, 2, 3))
        val (demande, envoi, fin) = t.recues
        assertTrue(demande.corps!!.contains("\"si_existe\":\"nouveau_fichier\""))
        assertEquals("PUT", envoi.methode)
        assertNull(envoi.entetes["Authorization"])
        assertNull(envoi.entetes["content-length"])
        assertEquals(3, envoi.corpsOctets!!.size)
        assertTrue(fin.url.endsWith("/espaces/depots/r1/finaliser"))
    }

    @Test
    fun `l adresse relative passe par l API avec la session`(): Unit = runBlocking {
        val t = Faux().apply { urlEnvoi = "/espaces/envoi/jt" }
        client(t).envoyerFichierEspace("e1", "d1", "a.pdf", null, byteArrayOf(1))
        val envoi = t.recues[1]
        assertEquals("https://etab.exemple/espaces/envoi/jt", envoi.url)
        assertNotNull(envoi.entetes["Authorization"])
    }

    @Test
    fun `refus avant envoi`() {
        assertNotNull(Espaces.refus("a.doc", 10))
        assertNotNull(Espaces.refus("a.pdf", 0))
        assertNotNull(Espaces.refus("a.pdf", Espaces.TAILLE_MAX + 1))
        assertNull(Espaces.refus("a.docx", 10))
    }

    @Test
    fun `seuls les personnels habilités voient le module`() {
        val droit = listOf(Droit("espaces.utiliser", "etablissement"))
        assertTrue(Capacites.espacePour(me("prof"), droit).contient(MODULE_ESPACES))
        assertFalse(Capacites.espacePour(me("parent"), droit).contient(MODULE_ESPACES))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(MODULE_ESPACES))
    }
}
