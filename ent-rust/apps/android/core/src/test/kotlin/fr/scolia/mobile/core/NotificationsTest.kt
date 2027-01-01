package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import java.time.ZoneId
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Préférences de notification (socle 8, D0) : décodage, validation des heures calmes, corps et libellés. */
class NotificationsTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)
    private val paris = ZoneId.of("Europe/Paris")

    @Test
    fun module_pour_tous_les_profils_avant_mon_compte() {
        for (m in listOf(me("parent"), me("eleve", "el1"), me("prof"))) {
            val e = Capacites.espacePour(m, emptyList())
            assertTrue(e.contient(MODULE_NOTIFICATIONS), m.role)
            // Le personnel a aussi « Mon repas au self » juste avant « Mon compte ».
            if (m.role == "prof") assertEquals(listOf(MODULE_NOTIFICATIONS, SelfRestauration.MODULE_MON_REPAS, SignalerDanger.MODULE, SignalementHarcelement.MODULE, Module.PROFIL), e.modules.takeLast(5))
            // La famille a aussi « Mes démarches » juste avant « Mon compte ».
            else if (m.role == "parent") assertEquals(listOf(MODULE_NOTIFICATIONS, ConsultationsDossier.MODULE, SignalementHarcelement.MODULE, Demarches.MODULE, Module.PROFIL), e.modules.takeLast(5))
            else assertEquals(listOf(MODULE_NOTIFICATIONS, ConsultationsDossier.MODULE, SignalementHarcelement.MODULE, Module.PROFIL), e.modules.takeLast(4))
        }
        assertFalse(Capacites.espacePour(Me("u", "x", "e", "prof", null, 1, "enrolement", "mot_de_passe", "mobile", false), emptyList()).contient(MODULE_NOTIFICATIONS))
    }

    @Test
    fun decode_les_reglages_et_les_envois() = runTest {
        val s = FauxServeur(mapOf(
            "GET /notifications/preferences" to ReponseHttp(200, """{"email":true,"sms":false,"push":true,"resume":"quotidien","calme_debut":1320,"calme_fin":420,"champ_futur":1}"""),
            "GET /notifications/envois" to ReponseHttp(200, """[{"id":"n1","canal":"push","kind":"annonce","titre":"Sortie","statut":"envoye","motif":null,"source_type":"annonce","source_id":"a1","planifie_pour":"2026-12-10T17:00:00Z","traite_le":"2026-12-10T17:01:00Z"}]"""),
        ))
        val p = client(s).mesPreferencesNotif()
        assertEquals(PreferencesNotif(true, false, true, "quotidien", 1320, 420), p)
        assertEquals("22:00", Notifications.heure(p.calmeDebut!!))
        assertEquals("07:00", Notifications.heure(p.calmeFin!!))
        val e = client(s).mesEnvoisNotif().single()
        assertEquals("Notification sur le téléphone · Envoyé · 10/12/2026 à 18h01", Notifications.libelleEnvoi(e, paris))
    }

    @Test
    fun saisie_des_heures() {
        assertEquals(1320, Notifications.minutes("22:00"))
        assertEquals(1350, Notifications.minutes(" 22h30 "))
        assertEquals(420, Notifications.minutes("7:00"))
        assertNull(Notifications.minutes("7:5"))
        assertNull(Notifications.minutes("24:00"))
        assertNull(Notifications.minutes("12:60"))
        assertNull(Notifications.minutes("abc"))
    }

    @Test
    fun heures_calmes_comme_le_serveur() {
        assertNull(Notifications.erreurCalme("", ""))
        assertNull(Notifications.erreurCalme("22:00", "07:00"))
        assertTrue(Notifications.erreurCalme("22:00", "") != null)
        assertTrue(Notifications.erreurCalme("", "07:00") != null)
        assertTrue(Notifications.erreurCalme("22:00", "22:00") != null)
        assertTrue(Notifications.erreurCalme("25:00", "07:00") != null)
        assertTrue(Notifications.resumeSansEffet(PreferencesNotif(email = false, push = false, sms = true, resume = "quotidien")))
        assertFalse(Notifications.resumeSansEffet(PreferencesNotif(email = false, push = true, resume = "quotidien")))
    }

    @Test
    fun enregistrer_envoie_le_corps_en_put_avec_la_cle() = runTest {
        val s = FauxServeur(mapOf("PUT /notifications/preferences" to ReponseHttp(200, """{"email":true,"sms":true,"push":false,"resume":"immediat","calme_debut":1320,"calme_fin":420}""")))
        val corps = Notifications.corps(true, true, false, "immediat", "22:00", "07:00")
        val r = client(s).definirPreferencesNotif(corps, cle = "k1")
        assertEquals(corps, r)
        val req = s.recues.single()
        assertEquals("k1", req.entetes["Idempotency-Key"])
        val j = Json.parseToJsonElement(req.corps!!).jsonObject
        assertEquals(setOf("email", "sms", "push", "resume", "calme_debut", "calme_fin"), j.keys)
        assertEquals("1320", j["calme_debut"]!!.jsonPrimitive.content)
        // Sans heures calmes : aucune des deux clés n'est envoyée (null).
        val sans = Json { explicitNulls = false; encodeDefaults = true }.encodeToString(PreferencesNotif.serializer(), Notifications.corps(true, false, true, "immediat", "", ""))
        assertEquals(setOf("email", "sms", "push", "resume"), Json.parseToJsonElement(sans).jsonObject.keys)
        assertEquals(Notifications.intention(corps), Notifications.intention(Notifications.corps(true, true, false, "immediat", "22:00", "07:00")))
    }
}
