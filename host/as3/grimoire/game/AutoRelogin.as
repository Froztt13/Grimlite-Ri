package grimoire.game
{
	import grimoire.Root;

	/**
	 * Auto-relogin helpers for detecting kicks, logging in, and connecting to a server.
	 */
	public class AutoRelogin
	{
		public static function IsTemporarilyKicked():String
		{
			try
			{
				return (Root.Game.mcLogin != null &&
					Root.Game.mcLogin.btnLogin != null &&
					Root.Game.mcLogin.btnLogin.visible == false) ? Root.TrueString : Root.FalseString;
			}
			catch (e:Error) {}
			return Root.FalseString;
		}

		public static function ResetServers():Boolean
		{
			try
			{
				if (Root.Game != null && Root.Game.serialCmd != null)
				{
					Root.Game.serialCmd.servers = [];
					return true;
				}
			}
			catch (e:Error) {}
			return false;
		}

		public static function Login():Boolean
		{
			var u:String = Root.Username;
			var p:String = Root.Password;
			if ((u == null || u.length == 0 || p == null || p.length == 0) &&
				Root.Game != null && Root.Game.mcLogin != null)
			{
				try
				{
					if (Root.Game.mcLogin.ni != null && Root.Game.mcLogin.pi != null)
					{
						var ni:String = String(Root.Game.mcLogin.ni.text || "");
						var pi:String = String(Root.Game.mcLogin.pi.text || "");
						if (ni.length > 0 && pi.length > 0)
						{
							u = ni;
							p = pi;
						}
					}
				}
				catch (e:Error) {}
			}
			return FixLogin(u, p);
		}

		public static function FixLogin(username:String, password:String):Boolean
		{
			if (username == null || username.length == 0 || password == null || password.length == 0)
			{
				return false;
			}
			try
			{
				if (Root.Game != null && Root.Game.mcLogin == null)
				{
					Root.Game.gotoAndPlay("Login");
				}
			}
			catch (e:Error) {}
			try
			{
				Root.Username = username;
				Root.Password = password;
				Root.Game.login(username, password);
				return true;
			}
			catch (e:Error) {}
			return false;
		}

		public static function AreServersLoaded():String
		{
			try
			{
				if (Root.Game.serialCmd != null && Root.Game.serialCmd.servers != null)
				{
					return (Root.Game.serialCmd.servers.length > 0) ? Root.TrueString : Root.FalseString;
				}
			}
			catch (e:Error) {}
			return Root.FalseString;
		}

		public static function Connect(name:String):void
		{
			try
			{
				var wanted:String = name != null ? name.toLowerCase() : "";
				var matched:Object = null;
				for each (var server:Object in Root.Game.serialCmd.servers)
				{
					if (server.sName == name)
					{
						matched = server;
						break;
					}
					if (matched == null && String(server.sName).toLowerCase() == wanted)
					{
						matched = server;
					}
				}
				if (matched != null)
				{
					matched.iMax = 5000;
					Root.Game.objServerInfo = matched;
					Root.Game.chatF.iChat = matched.iChat;
				}
				if (Root.Game.objServerInfo != null)
				{
					Root.Game.connectTo(Root.Game.objServerInfo.sIP, Root.Game.objServerInfo.iPort);
				}
			}
			catch (e:Error) {}
		}
	}
}
