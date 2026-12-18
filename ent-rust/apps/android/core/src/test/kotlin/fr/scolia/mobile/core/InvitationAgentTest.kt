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

/** Socle 11, lot MB3b : consultation et acceptation d'une invitation d'agent (routes publiques de `ent-api`). */
class InvitationAgentTest {
    private class Serveur(private val statut: Int, private val corps: String) : Transport {
        val recues = mutableListOf<RequeteHttp>()
        override suspend fun executer(requete: RequeteHttp): ReponseHttp {
            recues += requete
            return ReponseHttp(statut, corps)
        }
    }

    private val jeton = "ab".repeat(48)
    private fun client(t: Transport) = ApiClient(FauxServeur.BASE, t, { "session" }, appli = "android/1.4.2 (build 142)")

    @Test
    fun apercu_sans_session_et_sans_effet() = runTest {
        val s = Serveur(
            200,
            """{"etablissement_id":"e1","canal":"email","profil":"enseignant","expire_le":"2027-03-01T00:00:00Z","identite_existante":true,"avant_arrivee":false}""",
        )
        val a = client(s).consulterInvitationAgent(jeton)
        assertEquals("enseignant", a.profil)
        assertTrue(a.identiteExistante)
        val r = s.recues.single()
        assertEquals("POST", r.methode)
        assertTrue(r.url.endsWith("/invitations/personnel/consulter"))
        assertFalse(r.entetes.keys.any { it.equals("Authorization", true) }, "aucune session pour un aperçu")
        assertEquals(jeton, Json.parseToJsonElement(r.corps!!).jsonObject["token"]!!.jsonPrimitive.content)
    }

    @Test
    fun creation_envoie_le_mot_de_passe_et_pas_de_confirmation() = runTest {
        val s = Serveur(
            200,
            """{"resultat":"compte_cree","etablissement_id":"e1","passkey_a_enroler":true,"avant_arrivee":false,"casquettes":["principale"]}""",
        )
        val r = client(s).accepterInvitationAgent(InvitationAgentAcceptation(jeton, motDePasse = "motdepasse-long-1"))
        assertEquals("compte_cree", r.resultat)
        assertTrue(r.passkeyAEnroler)
        val q = s.recues.single()
        assertFalse(q.entetes.keys.any { it.equals("Authorization", true) })
        val corps = Json.parseToJsonElement(q.corps!!).jsonObject
        assertEquals("motdepasse-long-1", corps["mot_de_passe"]!!.jsonPrimitive.content)
        assertEquals("false", corps["confirmer_rattachement"]!!.jsonPrimitive.content)
    }

    @Test
    fun rattachement_exige_la_session_et_la_confirmation_explicite() = runTest {
        val s = Serveur(200, """{"resultat":"identite_rattachee","etablissement_id":"e1"}""")
        client(s).accepterInvitationAgent(InvitationAgentAcceptation(jeton, confirmerRattachement = true), authentifie = true)
        val q = s.recues.single()
        assertTrue(q.entetes.keys.any { it.equals("Authorization", true) })
        assertEquals("true", Json.parseToJsonElement(q.corps!!).jsonObject["confirmer_rattachement"]!!.jsonPrimitive.content)
    }

    @Test
    fun jamais_de_secret_dans_les_journaux() {
        val a = InvitationAgentAcceptation(jeton, motDePasse = "motdepasse-long-1")
        assertFalse(a.toString().contains("motdepasse"))
        assertFalse(a.toString().contains(jeton))
        assertFalse(InvitationAgentJeton(jeton).toString().contains(jeton))
        assertNull(a.email)
    }
}
